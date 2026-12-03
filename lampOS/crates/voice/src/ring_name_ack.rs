//! Optional silent acknowledgement. Bus parsing stays off the ring loop;
//! this supplies an amplitude, never authority, a face, a colour or a bearing.
use lamp_bus::{Bus, Kind, Message};
use lamp_msgs::{ExpressionFace, ExpressionLight, Voice, VoiceEvent, VoiceProgress};
use lamp_turn_owner::{BootId, MonoTime, Snapshot};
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
// At most one reader per ring process, including one still leaving an I/O
// call after Drop. A delayed filesystem cannot accumulate detached readers.
static READER_RUNNING: AtomicBool = AtomicBool::new(false);

struct ReaderLease;
impl Drop for ReaderLease {
    fn drop(&mut self) {
        READER_RUNNING.store(false, Ordering::Release);
    }
}

/// A fixed-size result of the reader's complete validation. No JSON, bus I/O,
/// allocations or blocking mutex acquisition occurs in the ring loop.
#[derive(Clone, Copy, Debug)]
struct Plan {
    read_us: u64,
    issued_us: u64,
    until_us: u64,
    turn: u64,
    request: u64,
    state: Voice,
    amplitude: Option<f32>,
}

#[derive(Default)]
struct Found {
    plan: Mutex<Option<Plan>>,
    head: Mutex<HeadIntake>,
    stop: AtomicBool,
}

/// The optional head intake retains loss even when hold and release are
/// sampled before the output loop next runs. Only the latest hand shapes the
/// face; cancellation survives until the gate consumes it.
#[derive(Default)]
struct HeadIntake {
    held: Option<(u64, u64)>,
    cancelled_at: Option<u64>,
}

impl HeadIntake {
    fn observe(&mut self, held: Option<(u64, u64)>, now: u64) {
        self.held = held.filter(|(_, until)| now < *until);
        if self.held.is_some() {
            self.cancelled_at = Some(now);
        }
    }
}

pub struct RingNameAck {
    found: Arc<Found>,
    gate: Gate,
    head_touch: bool,
    thread: Option<thread::JoinHandle<()>>,
}

/// Reject changed publisher/session identities for this worker lifetime. This
/// bounded fence cannot forget a retired session and accidentally accept it
/// again. A normal supervisor restart creates a new reader and fresh cutoff.
#[derive(Default)]
struct Reader {
    expected_session: String,
    light: Cursor,
    voice: Cursor,
    generation: u64,
    generation_since: u64,
    turn: Option<(u64, u64)>,
    retired: Option<u64>,
    phase: Option<(Voice, VoiceEvent)>,
    phase_since: u64,
}

#[derive(Default)]
struct Cursor {
    last: Option<Seen>,
    poisoned: bool,
}

struct Seen {
    boot: String,
    session: String,
    bus_sequence: u64,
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
                self.poisoned = true;
                return false;
            }
            if message == &old.message {
                return true;
            }
            if message.header.seq <= old.bus_sequence || sequence <= old.sequence || at < old.at_us
            {
                return false;
            }
        }
        self.last = Some(Seen {
            boot: message.header.boot.clone(),
            session: session.into(),
            bus_sequence: message.header.seq,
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
    !message.expired && !message.publisher_restarted && message.gap == 0
        && h.topic == topic && h.kind == Kind::Latest && h.enc == "json"
        && h.type_name.as_deref() == Some(ty) && h.source == source
        && h.boot.len() == 16 && h.boot.bytes().all(|b| b.is_ascii_hexdigit())
        && h.seq > 0 && h.at_us <= now && now - h.at_us < fresh
        // Existing Voice publishers put the boot clock in their payload.
        // If a header also declares a clock, it must agree.
        && h.clock.as_deref().is_none_or(|id| id == clock)
        && h.expires_ms.is_some_and(|ms| ms > 0 && ms <= fresh / 1_000
            && now - h.at_us < ms * 1_000)
}

impl Reader {
    fn new(controller_boot: BootId) -> Self {
        Self {
            expected_session: crate::process::boot_text(controller_boot),
            ..Self::default()
        }
    }

    fn read(
        &mut self,
        light: &Message,
        voice: &Message,
        clock: &str,
        started: u64,
        now: u64,
    ) -> Option<Plan> {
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
        if timing.session_id != self.expected_session
            || stamp.clock_id != clock
            || stamp.at_us < started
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
            self.turn = Some((timing.turn, timing.request));
            self.generation = 0;
        }
        if progress.audio_generation < self.generation {
            return None;
        }
        if progress.audio_generation > self.generation {
            self.generation = progress.audio_generation;
            self.generation_since = stamp.at_us;
        }
        if self.phase != Some((timing.state, timing.event)) {
            self.phase = Some((timing.state, timing.event));
            self.phase_since = stamp.at_us;
        }
        if matches!(
            timing.event,
            VoiceEvent::Cancelled | VoiceEvent::Finished | VoiceEvent::Interrupted
        ) {
            self.retired = Some(self.retired.map_or(timing.turn, |old| old.max(timing.turn)));
        }
        // Ordinary rest retains the last completed turn number. It may
        // acknowledge a NEW name under live capture/admission authority;
        // a retired Listening turn still cannot revive its old cue.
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
            light,
            ExpressionLight::TOPIC,
            ExpressionLight::TYPE,
            "expression",
            clock,
            now,
            lamp_msgs::EXPRESSION_LEASE_US,
        ) {
            return None;
        }
        let light_value = light.parse::<ExpressionLight>().ok()?;
        light_value.check().ok()?;
        let lease = &light_value.lease;
        if !lease.valid_at(clock, now)
            || lease.issued_us < started
            || lease.issued_us < self.generation_since
            || lease.issued_us < self.phase_since
            || lease.issued_us > light.header.at_us
            || lease.voice_session_id != timing.session_id
            || (lease.turn, lease.request) != (timing.turn, timing.request)
            || !matches!(
                (light_value.face, timing.state),
                (ExpressionFace::Resting, Voice::Resting)
                    | (ExpressionFace::Listening, Voice::Listening)
            )
            || !self
                .light
                .take(light, &lease.session_id, lease.sequence, lease.issued_us)
        {
            return None;
        }
        let amplitude = light_value.name_ack;
        if amplitude.is_some_and(|value| !value.is_finite() || !(0.0..=1.0).contains(&value)) {
            return None;
        }
        // The person's current setting is checked again by the actual face.
        if amplitude.is_some() && !light_value.setting.on {
            return None;
        }
        Some(Plan {
            read_us: now,
            issued_us: lease.issued_us,
            until_us: lease
                .valid_until_us
                .min(stamp.at_us.saturating_add(VOICE_FRESH_US)),
            turn: timing.turn,
            request: timing.request,
            state: timing.state,
            // Zero marks the start of an envelope, not an ordinary frame.
            amplitude,
        })
    }
}

/// Once interrupted, the same envelope cannot resume. Only an ordinary fresh
/// plan rearms it. The marker is not a permission and cannot renew a lease.
struct Gate {
    blocked: bool,
    // Cancellation time, then the issued time of the ordinary rearming frame.
    // Neither a cached ordinary frame nor an older cue can cross this fence.
    issued_cutoff_us: u64,
    active: bool,
    began_us: Option<u64>,
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            blocked: true,
            issued_cutoff_us: 0,
            active: false,
            began_us: None,
        }
    }
}

impl Gate {
    fn cancel(&mut self, now: u64) {
        self.issued_cutoff_us = self.issued_cutoff_us.max(now);
        self.blocked = true;
        self.active = false;
        self.began_us = None;
    }

    fn tick(
        &mut self,
        plan: Option<Plan>,
        now: u64,
        boot: BootId,
        authority: Option<Snapshot>,
        allowed: bool,
    ) -> Option<f32> {
        let plan = plan.filter(|p| {
            p.issued_us <= now
                && p.read_us <= now
                && now - p.read_us < READ_FRESH_US
                && now < p.until_us
        });
        let Some(plan) = plan else {
            self.cancel(now);
            return None;
        };
        let permitted = allowed
            && authority.is_some_and(|state| {
                state.boot() == boot
                    && state.listening_ready(MonoTime::from_micros(now))
                    && state.playback().is_none()
                    && match state.owner() {
                        Some(owner) => {
                            state.input_active()
                                && owner.turn() == plan.turn
                                && plan.request == plan.turn
                                && plan.state == Voice::Listening
                        }
                        // Rest keeps its last completed turn number. Actual
                        // capture/admission leases establish readiness here.
                        None => plan.request == plan.turn && plan.state == Voice::Resting,
                    }
            });
        if !permitted {
            self.cancel(now);
            return None;
        }
        let Some(amplitude) = plan.amplitude else {
            // Permission is required even for an ordinary frame. An old
            // cached frame (including one issued at cancellation) cannot
            // erase a hold/revoke observed earlier in the control drain.
            if plan.issued_us > self.issued_cutoff_us {
                self.issued_cutoff_us = plan.issued_us;
                self.blocked = false;
            }
            self.active = false;
            self.began_us = None;
            return None;
        };
        if self.blocked || plan.issued_us <= self.issued_cutoff_us {
            return None;
        }
        let began = *self.began_us.get_or_insert(now);
        if now < began || now - began >= CUE_MAX_US {
            self.cancel(now);
            return None;
        }
        self.active = true;
        self.active.then_some(amplitude)
    }
}

impl RingNameAck {
    /// An observed loss stays consumed even when a second control in the same
    /// drain restores permission before the next render pass.
    pub(crate) fn cancel(&mut self, now: u64) {
        self.gate.cancel(now);
    }

    pub fn on(
        root: &Path,
        clock: &str,
        controller_boot: BootId,
        head_touch: bool,
    ) -> io::Result<Self> {
        READER_RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "name acknowledgement reader still running",
                )
            })?;
        let lease = ReaderLease;
        let bus = Bus::new(root)?;
        let clock = clock.to_owned();
        let started = lamp_ipc::monotonic_us();
        let found = Arc::new(Found::default());
        let reading = Arc::clone(&found);
        let worker = thread::Builder::new()
            .name("voice-ring-name-ack".into())
            .spawn(move || {
                let _lease = lease;
                let mut reader = Reader::new(controller_boot);
                while !reading.stop.load(Ordering::Acquire) {
                    // Each latest read is bounded by lamp_bus::MOST_BYTES. There
                    // are two plan reads and, only with head touch enabled,
                    // one head read; no subscription or retry backlog.
                    if head_touch {
                        let held = bus
                            .latest(lamp_msgs::TouchState::TOPIC)
                            .ok()
                            .flatten()
                            .and_then(|message| crate::ring_head::held(&message));
                        if let Ok(mut head) = reading.head.lock() {
                            head.observe(held, lamp_ipc::monotonic_us());
                        }
                    }
                    let light = bus.latest(ExpressionLight::TOPIC).ok().flatten();
                    let voice = bus.latest(VoiceProgress::TOPIC).ok().flatten();
                    let now = lamp_ipc::monotonic_us();
                    let plan = light
                        .as_ref()
                        .zip(voice.as_ref())
                        .and_then(|(light, voice)| reader.read(light, voice, &clock, started, now));
                    if let Ok(mut slot) = reading.plan.lock() {
                        *slot = plan;
                    }
                    thread::park_timeout(Duration::from_micros(POLL_US));
                }
            })?;
        Ok(Self {
            found,
            gate: Gate {
                issued_cutoff_us: started,
                ..Gate::default()
            },
            head_touch,
            thread: Some(worker),
        })
    }

    /// With both switches on, this is also the face's head intake, so an
    /// observed hold cannot be overwritten by release before cancellation.
    pub(crate) fn hand(&self, now: u64) -> Option<Option<u64>> {
        self.head_touch.then(|| {
            self.found.head.try_lock().ok().and_then(|head| {
                head.held
                    .filter(|(_, until)| now < *until)
                    .map(|(held, _)| held)
            })
        })
    }

    /// Check the actual face at each output boundary, including after light
    /// intake. Both the worker and renderer use the same suppression policy.
    pub(crate) fn tick_face(
        &mut self,
        now: u64,
        boot: BootId,
        authority: Option<Snapshot>,
        allowed: bool,
        face: &crate::ring_face::Face,
        mood: crate::ring_face::Mood,
    ) -> Option<f32> {
        self.tick(now, boot, authority, allowed && face.name_ack_allowed(mood))
    }

    /// Called on every ring pass, including hold/lapse passes, so a blocked
    /// cue is consumed rather than replayed when ordinary output resumes.
    pub fn tick(
        &mut self,
        now: u64,
        boot: BootId,
        authority: Option<Snapshot>,
        allowed: bool,
    ) -> Option<f32> {
        if self.head_touch {
            let Ok(mut head) = self.found.head.try_lock() else {
                self.gate.cancel(now);
                return None;
            };
            if let Some(at) = head.cancelled_at.take() {
                self.gate.cancel(at);
            }
            if head.held.is_some_and(|(_, until)| now < until) {
                self.gate.cancel(now);
                return None;
            }
        }
        let plan = self.found.plan.try_lock().ok().and_then(|slot| *slot);
        self.gate.tick(plan, now, boot, authority, allowed)
    }
}

impl Drop for RingNameAck {
    fn drop(&mut self) {
        self.found.stop.store(true, Ordering::Release);
        if let Some(worker) = self.thread.take() {
            worker.thread().unpark();
            // Never wait for filesystem I/O on the output worker. The lease
            // stays held until the reader actually exits, preventing overlap.
            if worker.is_finished() {
                let _ = worker.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_msgs::{ClockStamp, ExpressionLease, Light, VoiceTiming};
    use lamp_turn_owner::{AdmissionState, CaptureState, Controller, Permission};

    const AT: u64 = 10_000_000;
    fn reader() -> Reader {
        Reader::new(BootId::new([7; 16]).unwrap())
    }
    fn session() -> String {
        crate::process::boot_text(BootId::new([7; 16]).unwrap())
    }
    fn values(at: u64) -> (ExpressionLight, VoiceProgress) {
        (
            ExpressionLight {
                lease: ExpressionLease {
                    clock_id: "boot".into(),
                    session_id: "expression-1".into(),
                    voice_session_id: session(),
                    sequence: 1,
                    turn: 0,
                    request: 0,
                    issued_us: at,
                    apply_us: at,
                    valid_until_us: at + 200_000,
                },
                setting: Light::new(true, "warm", 1).unwrap(),
                face: ExpressionFace::Resting,
                brightness: 0.1,
                name_ack: Some(1.0),
            },
            VoiceProgress {
                timing: VoiceTiming {
                    stamp: ClockStamp {
                        clock_id: "boot".into(),
                        at_us: at,
                        sequence: 1,
                    },
                    session_id: session(),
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
        )
    }
    fn message<T: serde::Serialize>(
        value: &T,
        topic: &str,
        ty: &str,
        source: &str,
        at: u64,
        sequence: u64,
        ttl: u64,
    ) -> Message {
        Message {
            header: lamp_bus::Header {
                topic: topic.into(),
                kind: Kind::Latest,
                enc: "json".into(),
                type_name: Some(ty.into()),
                source: source.into(),
                boot: "0123456789abcdef".into(),
                seq: sequence,
                at_us: at,
                at_unix_ms: 1,
                expires_ms: Some(ttl),
                clock: None,
            },
            payload: serde_json::to_vec(value).unwrap(),
            gap: 0,
            publisher_restarted: false,
            expired: false,
        }
    }
    fn pair(light: &ExpressionLight, voice: &VoiceProgress) -> (Message, Message) {
        (
            message(
                light,
                ExpressionLight::TOPIC,
                ExpressionLight::TYPE,
                "expression",
                light.lease.issued_us,
                light.lease.sequence,
                200,
            ),
            message(
                voice,
                VoiceProgress::TOPIC,
                VoiceProgress::TYPE,
                "voice",
                voice.timing.stamp.at_us,
                voice.timing.stamp.sequence,
                500,
            ),
        )
    }
    fn read(light: &ExpressionLight, voice: &VoiceProgress) -> Option<Plan> {
        let (light, voice) = pair(light, voice);
        reader().read(&light, &voice, "boot", AT, AT)
    }
    fn ready(at: u64) -> (BootId, Snapshot) {
        let boot = BootId::new([7; 16]).unwrap();
        let now = MonoTime::from_micros(at);
        let until = MonoTime::from_micros(at + 400_000);
        let mut controller = Controller::new(boot, now);
        controller
            .set_microphone_permission(now, Permission::Allowed)
            .unwrap();
        controller
            .set_capture(now, CaptureState::RetainingUntil(until))
            .unwrap();
        controller
            .set_admission(now, AdmissionState::OpenUntil(until))
            .unwrap();
        (boot, controller.snapshot(now).unwrap())
    }
    fn armed(plan: Plan, at: u64, boot: BootId, authority: Snapshot) -> Gate {
        let mut gate = Gate::default();
        gate.tick(
            Some(Plan {
                amplitude: None,
                issued_us: plan.issued_us - 1,
                ..plan
            }),
            at,
            boot,
            Some(authority),
            true,
        );
        gate
    }

    #[test]
    fn only_matching_fresh_declared_sources_and_clocks_are_taken() {
        let (light, voice) = values(AT);
        assert!(read(&light, &voice).is_some());
        for side in [false, true] {
            for bad in 0..10 {
                let (mut light, mut voice) = pair(&light, &voice);
                let m = if side { &mut light } else { &mut voice };
                match bad {
                    0 => m.header.source = "replay".into(),
                    1 => m.header.type_name = None,
                    2 => m.header.kind = Kind::Event,
                    3 => m.header.clock = Some("other-boot".into()),
                    4 => m.header.at_us = AT + 1,
                    5 => m.header.at_us = AT - 500_001,
                    6 => m.expired = true,
                    7 => m.header.boot.clear(),
                    8 => m.header.seq = 0,
                    _ => m.header.expires_ms = Some(u64::MAX),
                }
                assert!(
                    reader().read(&light, &voice, "boot", AT, AT).is_none(),
                    "side {side}, bad {bad}"
                );
            }
        }
    }

    #[test]
    fn lease_identity_future_expiry_and_numeric_abuse_are_refused() {
        for bad in 0..14 {
            let (mut light, voice) = values(AT);
            match bad {
                0 => light.lease.clock_id = "old-boot".into(),
                1 => light.lease.voice_session_id = "old-voice".into(),
                2 => light.lease.turn = 1,
                3 => light.lease.request = 1,
                4 => light.lease.apply_us = AT + 1,
                5 => light.lease.valid_until_us = AT,
                6 => light.lease.valid_until_us = u64::MAX,
                7 => light.lease.sequence = 0,
                8 => light.name_ack = Some(-0.1),
                9 => light.name_ack = Some(1.1),
                10 => light.name_ack = Some(f32::NAN),
                11 => light.name_ack = Some(f32::INFINITY),
                12 => light.brightness = f32::INFINITY,
                _ => light.face = ExpressionFace::Unavailable,
            }
            // JSON encodes nonfinite optional floats as null: absence is
            // also safe, provided it cannot produce an amplitude.
            assert!(
                read(&light, &voice).is_none_or(|p| p.amplitude.is_none()),
                "bad {bad}"
            );
        }
        let (mut light, voice) = values(AT);
        light.name_ack = None;
        assert!(read(&light, &voice).unwrap().amplitude.is_none());
        light.name_ack = Some(0.0);
        assert_eq!(read(&light, &voice).unwrap().amplitude, Some(0.0));
    }

    #[test]
    fn held_speaking_unavailable_and_terminal_progress_never_grant_a_cue() {
        for bad in 0..7 {
            let (mut light, mut voice) = values(AT);
            match bad {
                0 => {
                    voice.held = true;
                    voice.timing.state = Voice::Listening;
                }
                1 => voice.timing.state = Voice::Speaking,
                2 => voice.timing.accepting_input = false,
                3 => voice.timing.event = VoiceEvent::Cancelled,
                4 => {
                    voice.timing.event = VoiceEvent::Finished;
                    voice.timing.state = Voice::Listening;
                    light.face = ExpressionFace::Listening;
                }
                5 => voice.audio_generation = 0,
                _ => voice.timing.stamp.clock_id = "other".into(),
            }
            assert!(read(&light, &voice).is_none(), "bad {bad}");
        }
    }

    #[test]
    fn regressions_restarts_and_terminal_turn_revival_are_fenced() {
        let (mut light, mut voice) = values(AT);
        let mut reader = reader();
        let (first_light, first_voice) = pair(&light, &voice);
        assert!(
            reader
                .read(&first_light, &first_voice, "boot", AT, AT)
                .is_some()
        );
        assert!(
            reader
                .read(&first_light, &first_voice, "boot", AT, AT)
                .is_some()
        );
        light.lease.sequence = 2;
        light.lease.issued_us += 1;
        light.lease.apply_us += 1;
        voice.timing.stamp.sequence = 2;
        voice.timing.stamp.at_us += 1;
        let (new_light, new_voice) = pair(&light, &voice);
        assert!(
            reader
                .read(&new_light, &new_voice, "boot", AT, AT + 1)
                .is_some()
        );
        assert!(
            reader
                .read(&first_light, &new_voice, "boot", AT, AT + 1)
                .is_none()
        );
        assert!(
            reader
                .read(&new_light, &first_voice, "boot", AT, AT + 1)
                .is_none()
        );
        for side in [true, false] {
            let (mut l, mut v) = (new_light.clone(), new_voice.clone());
            let m = if side { &mut l } else { &mut v };
            m.header.boot = "fedcba9876543210".into();
            assert!(reader.read(&l, &v, "boot", AT, AT + 1).is_none());
        }
        // A rejected restart is remembered even if its invalid result was
        // coalesced before the output tick and an old frame returns later.
        assert!(
            reader
                .read(&new_light, &new_voice, "boot", AT, AT + 1)
                .is_none()
        );
        light.lease.session_id = "expression-2".into();
        light.lease.sequence += 1;
        let (l, v) = pair(&light, &voice);
        assert!(reader.read(&l, &v, "boot", AT, AT + 1).is_none());
        voice.timing.event = VoiceEvent::Cancelled;
        voice.timing.stamp.sequence += 1;
        let (l, v) = pair(&light, &voice);
        assert!(reader.read(&l, &v, "boot", AT, AT + 1).is_none());
        voice.timing.event = VoiceEvent::State;
        voice.timing.stamp.sequence += 1;
        voice.audio_generation += 1;
        let (l, v) = pair(&light, &voice);
        assert!(reader.read(&l, &v, "boot", AT, AT + 1).is_none());
    }

    #[test]
    fn authority_loss_hold_and_expiry_consume_the_whole_envelope() {
        let (light, voice) = values(AT);
        let plan = read(&light, &voice).unwrap();
        let (boot, authority) = ready(AT);
        // A reader starting halfway through a cue must see an ordinary plan.
        assert_eq!(
            Gate::default().tick(Some(plan), AT, boot, Some(authority), true),
            None
        );
        for failure in 0..5 {
            let mut gate = armed(plan, AT, boot, authority);
            assert_eq!(
                gate.tick(Some(plan), AT, boot, Some(authority), true),
                Some(1.0)
            );
            let result = match failure {
                0 => gate.tick(Some(plan), AT + 1, boot, Some(authority), false),
                1 => gate.tick(None, AT + 1, boot, Some(authority), true),
                2 => gate.tick(Some(plan), AT + 1, boot, None, true),
                3 => gate.tick(Some(plan), AT + READ_FRESH_US, boot, Some(authority), true),
                _ => gate.tick(
                    Some(Plan {
                        until_us: AT,
                        ..plan
                    }),
                    AT,
                    boot,
                    Some(authority),
                    true,
                ),
            };
            assert_eq!(result, None);
            assert_eq!(
                gate.tick(Some(plan), AT + 2, boot, Some(authority), true),
                None
            );
            let recovered = AT + READ_FRESH_US + 1;
            let ordinary = Plan {
                amplitude: None,
                issued_us: recovered,
                read_us: recovered,
                ..plan
            };
            gate.tick(Some(ordinary), recovered, boot, Some(authority), true);
            let cue = Plan {
                issued_us: recovered + 1,
                read_us: recovered + 1,
                ..plan
            };
            assert_eq!(
                gate.tick(Some(cue), recovered + 1, boot, Some(authority), true),
                Some(1.0)
            );
        }
        let (wrong, _) = ready(AT);
        let wrong = BootId::new(wrong.bytes().map(|b| b + 1)).unwrap();
        let mut gate = armed(plan, AT, boot, authority);
        assert_eq!(
            gate.tick(Some(plan), AT, wrong, Some(authority), true),
            None
        );
        let mut gate = armed(plan, AT, boot, authority);
        assert_eq!(
            gate.tick(
                Some(Plan {
                    turn: 8,
                    request: 8,
                    state: Voice::Listening,
                    ..plan
                }),
                AT,
                boot,
                Some(authority),
                true
            ),
            None
        );
    }

    #[test]
    fn absent_amplitude_keeps_render_exact_and_cue_respects_light_off_and_levels() {
        use crate::ring_face::{Face, Lit, Mood};
        for level in 1..=5 {
            let mut plain = Face::new();
            let mut absent = Face::new();
            let mut cue = Face::new();
            for face in [&mut plain, &mut absent, &mut cue] {
                face.light(Lit::of(true, "warm", level).unwrap());
            }
            let mut brighter = false;
            for at in (AT..AT + 500_000).step_by(25_000) {
                let expected = plain.render(Mood::Resting, 0, at, 40);
                assert_eq!(
                    absent.render_name_ack(Mood::Resting, 0, at, 40, None),
                    expected
                );
                let shown = cue.render_name_ack(Mood::Resting, 0, at, 40, Some(1.0));
                brighter |= shown.iter().zip(expected).any(|(a, b)| a.red > b.red);
                assert!(
                    shown
                        .iter()
                        .all(|p| p.red <= 40 && p.green <= 40 && p.blue <= 40)
                );
            }
            assert!(brighter, "level {level}");
        }
        for mood in [Mood::Thinking, Mood::Speaking, Mood::Offline] {
            let mut ordinary = Face::new();
            let mut attempted = Face::new();
            assert_eq!(
                attempted.render_name_ack(mood, 0, AT, 40, Some(1.0)),
                ordinary.render(mood, 0, AT, 40)
            );
        }
        for mood in [
            Mood::Resting,
            Mood::Listening,
            Mood::Thinking,
            Mood::Speaking,
        ] {
            for amplitude in [
                None,
                Some(0.0),
                Some(-1.0),
                Some(f32::NAN),
                Some(f32::INFINITY),
                Some(1.0),
            ] {
                let mut ordinary = Face::new();
                let mut attempted = Face::new();
                ordinary.light(Lit::of(false, "warm", 1).unwrap());
                attempted.light(Lit::of(false, "warm", 1).unwrap());
                assert_eq!(
                    attempted.render_name_ack(mood, 0, AT, 40, amplitude),
                    ordinary.render(mood, 0, AT, 40)
                );
            }
        }
    }

    #[test]
    fn actual_face_suppression_consumes_the_cue_before_release() {
        use crate::ring_face::{Face, Lit, Mood};
        for ordinary_mood in [Mood::Resting, Mood::Listening] {
            for reason in 0..9 {
                let (light, voice) = values(AT);
                let plan = read(&light, &voice).unwrap();
                let (boot, authority) = ready(AT);
                let found = Arc::new(Found::default());
                *found.plan.lock().unwrap() = Some(plan);
                let mut ack = RingNameAck {
                    found,
                    gate: armed(plan, AT, boot, authority),
                    head_touch: false,
                    thread: None,
                };
                let mut face = Face::new();
                assert_eq!(
                    ack.tick_face(AT, boot, Some(authority), true, &face, ordinary_mood),
                    Some(1.0)
                );
                let held_mood = match reason {
                    0 => {
                        face.hand(Some(10_000));
                        ordinary_mood
                    }
                    1 => {
                        face.light(Lit::of(false, "warm", 1).unwrap());
                        ordinary_mood
                    }
                    2 => {
                        face.skill_light(Lit::of(true, "blue", 1));
                        ordinary_mood
                    }
                    3 => {
                        face.pixels(Some(&[[1, 2, 3]; lamp_ring::PIXEL_COUNT]));
                        ordinary_mood
                    }
                    4 => {
                        face.pattern(Some((
                            lamp_msgs::LightPattern {
                                kind: lamp_msgs::PatternKind::Breathe,
                                period_ms: 2_000,
                                low: 1,
                            },
                            AT,
                        )));
                        ordinary_mood
                    }
                    5 => {
                        face.fade(Some(500), AT);
                        ordinary_mood
                    }
                    6 => Mood::Thinking,
                    7 => Mood::Speaking,
                    _ => Mood::Offline,
                };
                // This is the same boundary called by both production render
                // paths, after any light intake has changed the actual face.
                assert!(!face.name_ack_allowed(held_mood), "reason {reason}");
                let cue = ack.tick_face(AT + 10_000, boot, Some(authority), true, &face, held_mood);
                assert_eq!(cue, None, "reason {reason}");
                let mut ordinary = face.clone();
                assert_eq!(
                    face.render_name_ack(held_mood, 0, AT + 10_000, 40, cue),
                    ordinary.render(held_mood, 0, AT + 10_000, 40),
                );
                face.hand(None);
                face.light(Lit::of(true, "warm", 1).unwrap());
                face.skill_light(None);
                face.pixels(None);
                face.pattern(None);
                face.fade(None, AT + 20_000);
                assert!(face.name_ack_allowed(ordinary_mood));
                let cue = ack.tick_face(
                    AT + 20_000,
                    boot,
                    Some(authority),
                    true,
                    &face,
                    ordinary_mood,
                );
                assert_eq!(cue, None, "release cannot revive reason {reason}");
                let mut ordinary = face.clone();
                assert_eq!(
                    face.render_name_ack(ordinary_mood, 0, AT + 20_000, 40, cue),
                    ordinary.render(ordinary_mood, 0, AT + 20_000, 40),
                );
            }
        }
    }

    #[test]
    fn head_release_counterfactual_without_face_eligibility_revives_cue() {
        use crate::ring_face::{Face, Mood};
        let (light, voice) = values(AT);
        let plan = read(&light, &voice).unwrap();
        let (boot, authority) = ready(AT);
        let mut gate = armed(plan, AT, boot, authority);
        let mut face = Face::new();
        face.hand(Some(10_000));
        let cue = gate.tick(Some(plan), AT + 10_000, boot, Some(authority), true);
        assert_eq!(cue, Some(1.0));
        let mut ordinary = face.clone();
        assert_eq!(
            face.render_name_ack(Mood::Resting, 0, AT + 10_000, 40, cue),
            ordinary.render(Mood::Resting, 0, AT + 10_000, 40),
        );
        face.hand(None);
        ordinary.hand(None);
        let cue = gate.tick(Some(plan), AT + 20_000, boot, Some(authority), true);
        assert_eq!(cue, Some(1.0), "old wiring keeps the suppressed cue alive");
        assert_ne!(
            face.render_name_ack(Mood::Resting, 0, AT + 20_000, 40, cue),
            ordinary.render(Mood::Resting, 0, AT + 20_000, 40),
            "the same cue visibly returns without any ordinary rearm",
        );
    }

    #[test]
    fn only_the_current_input_owner_can_acknowledge_while_listening() {
        use lamp_turn_owner::AdmittedInput;
        let boot = BootId::new([7; 16]).unwrap();
        let now = MonoTime::from_micros(AT);
        let until = MonoTime::from_micros(AT + 400_000);
        let mut owner = Controller::new(boot, now);
        owner
            .set_microphone_permission(now, Permission::Allowed)
            .unwrap();
        owner
            .set_capture(now, CaptureState::RetainingUntil(until))
            .unwrap();
        owner
            .set_admission(now, AdmissionState::OpenUntil(until))
            .unwrap();
        let turn = owner.admit(now, AdmittedInput::NewTurn).unwrap();
        let authority = owner.snapshot(now).unwrap();
        let (mut light, mut voice) = values(AT);
        light.lease.turn = turn.turn();
        light.lease.request = turn.turn();
        light.face = ExpressionFace::Listening;
        voice.timing.turn = turn.turn();
        voice.timing.request = turn.turn();
        voice.timing.state = Voice::Listening;
        let plan = read(&light, &voice).unwrap();
        let mut gate = armed(plan, AT, boot, authority);
        assert_eq!(
            gate.tick(Some(plan), AT, boot, Some(authority), true),
            Some(1.0)
        );
        owner.input_ended(now, turn).unwrap();
        assert_eq!(
            gate.tick(
                Some(plan),
                AT,
                boot,
                Some(owner.snapshot(now).unwrap()),
                true
            ),
            None
        );
        let mut gate = armed(plan, AT, boot, authority);
        assert_eq!(
            gate.tick(
                Some(Plan {
                    turn: turn.turn() + 1,
                    ..plan
                }),
                AT,
                boot,
                Some(authority),
                true
            ),
            None
        );
        for permission in [Permission::Unknown, Permission::Denied, Permission::Allowed] {
            let mut owner = Controller::new(boot, now);
            owner.set_microphone_permission(now, permission).unwrap();
            let mut gate = armed(plan, AT, boot, authority);
            assert_eq!(
                gate.tick(
                    Some(plan),
                    AT,
                    boot,
                    Some(owner.snapshot(now).unwrap()),
                    true
                ),
                None
            );
        }
    }

    #[test]
    fn renewal_cannot_extend_one_cue_forever() {
        let (light, voice) = values(AT);
        let plan = read(&light, &voice).unwrap();
        let (boot, authority) = ready(AT);
        let mut gate = armed(plan, AT, boot, authority);
        assert_eq!(
            gate.tick(Some(plan), AT, boot, Some(authority), true),
            Some(1.0)
        );
        let later = AT + CUE_MAX_US;
        let (_, authority) = ready(later);
        let renewed = Plan {
            read_us: later,
            issued_us: later,
            until_us: later + 200_000,
            ..plan
        };
        assert_eq!(
            gate.tick(Some(renewed), later, boot, Some(authority), true),
            None
        );
        assert_eq!(
            gate.tick(Some(renewed), later + 1, boot, Some(authority), true),
            None
        );
    }

    #[test]
    fn a_matching_light_and_voice_from_another_controller_are_refused() {
        let (mut light, mut voice) = values(AT);
        light.lease.voice_session_id = "old-controller".into();
        voice.timing.session_id = "old-controller".into();
        assert!(read(&light, &voice).is_none());
    }

    #[test]
    fn new_cue_after_a_completed_conversation_uses_actual_resting_authority() {
        let (mut light, mut voice) = values(AT);
        light.lease.turn = 7;
        light.lease.request = 7;
        voice.timing.turn = 7;
        voice.timing.request = 7;
        voice.timing.event = VoiceEvent::Finished;
        let plan = read(&light, &voice).unwrap();
        let (boot, authority) = ready(AT);
        let mut gate = armed(plan, AT, boot, authority);
        assert_eq!(
            gate.tick(Some(plan), AT, boot, Some(authority), true),
            Some(1.0)
        );
        assert_eq!(gate.tick(Some(plan), AT, boot, None, true), None);
        assert_eq!(gate.tick(Some(plan), AT, boot, Some(authority), true), None);
        // Even a still-valid old light lease cannot cross the phase edge.
        let mut reader = reader();
        voice.timing.stamp.at_us += 1;
        voice.timing.stamp.sequence += 1;
        let (l, v) = pair(&light, &voice);
        assert!(reader.read(&l, &v, "boot", AT, AT + 1).is_none());
    }

    #[test]
    fn latched_control_loss_does_not_need_a_render_between_revoke_and_restore() {
        let (light, voice) = values(AT);
        let plan = read(&light, &voice).unwrap();
        let (boot, authority) = ready(AT);
        let mut gate = armed(plan, AT, boot, authority);
        assert_eq!(
            gate.tick(Some(plan), AT, boot, Some(authority), true),
            Some(1.0)
        );
        gate.cancel(AT + 1);
        // The control drain has already restored the original readiness.
        assert_eq!(
            gate.tick(Some(plan), AT + 1, boot, Some(authority), true),
            None
        );
    }

    #[test]
    fn cached_ordinary_then_delayed_positive_cannot_undo_control_cancellation() {
        let (mut light, voice) = values(AT);
        light.name_ack = None;
        let mut reader = reader();
        let (l, v) = pair(&light, &voice);
        let ordinary = reader.read(&l, &v, "boot", AT, AT).unwrap();
        let (boot, authority) = ready(AT);
        let found = Arc::new(Found::default());
        *found.plan.lock().unwrap() = Some(ordinary);
        let mut ack = RingNameAck {
            found,
            gate: Gate::default(),
            head_touch: false,
            thread: None,
        };
        ack.tick(AT, boot, Some(authority), true);
        assert!(!ack.gate.blocked);

        // P1 was published before the hold, but the 20 ms reader has not
        // sampled it when the hold/release drain cancels the gate at 10 ms.
        light.name_ack = Some(1.0);
        light.lease.sequence += 1;
        light.lease.issued_us = AT + 5_000;
        light.lease.apply_us = light.lease.issued_us;
        ack.cancel(AT + 10_000);
        assert_eq!(ack.tick(AT + 10_000, boot, Some(authority), true), None);
        assert!(ack.gate.blocked, "cached P0 must not erase cancellation");
        let (l, v) = pair(&light, &voice);
        let delayed = reader.read(&l, &v, "boot", AT, AT + 20_000).unwrap();
        *ack.found.plan.lock().unwrap() = Some(delayed);
        assert_eq!(ack.tick(AT + 20_000, boot, Some(authority), true), None);
    }

    #[test]
    fn zero_start_cannot_rearm_startup_or_a_cancelled_envelope() {
        let (mut light, voice) = values(AT);
        light.name_ack = Some(0.0);
        let zero = read(&light, &voice).unwrap();
        assert_eq!(zero.amplitude, Some(0.0));
        let (boot, authority) = ready(AT);
        for cancelled in [false, true] {
            let mut gate = if cancelled {
                armed(zero, AT, boot, authority)
            } else {
                Gate::default()
            };
            if cancelled {
                gate.cancel(AT);
            }
            let zero = Plan {
                issued_us: AT + 1,
                read_us: AT + 1,
                ..zero
            };
            assert_eq!(
                gate.tick(Some(zero), AT + 1, boot, Some(authority), true),
                None
            );
            assert!(gate.blocked);
            assert_eq!(
                gate.tick(
                    Some(Plan {
                        amplitude: Some(1.0),
                        issued_us: AT + 2,
                        ..zero
                    }),
                    AT + 2,
                    boot,
                    Some(authority),
                    true
                ),
                None
            );
        }
        // Once legitimately armed, zero starts the same bounded envelope.
        let mut gate = armed(zero, AT, boot, authority);
        assert_eq!(
            gate.tick(Some(zero), AT, boot, Some(authority), true),
            Some(0.0)
        );
        assert_eq!(gate.began_us, Some(AT));
    }

    #[test]
    fn rearm_requires_strictly_new_eligible_ordinary_then_a_later_cue() {
        let (light, voice) = values(AT);
        let plan = read(&light, &voice).unwrap();
        let (boot, authority) = ready(AT);
        let mut gate = armed(plan, AT, boot, authority);
        gate.cancel(AT + 10);
        let ordinary = Plan {
            amplitude: None,
            issued_us: AT + 10,
            read_us: AT + 11,
            ..plan
        };
        gate.tick(Some(ordinary), AT + 11, boot, Some(authority), true);
        assert!(gate.blocked, "equal cancellation timestamp is not fresh");

        for failure in 0..5 {
            let ordinary = Plan {
                issued_us: AT + 12,
                read_us: AT + 12,
                ..ordinary
            };
            let mut gate = armed(plan, AT, boot, authority);
            gate.cancel(AT + 10);
            let (candidate, current, allowed) = match failure {
                0 => (ordinary, Some(authority), false),
                1 => (ordinary, None, true),
                2 => (
                    Plan {
                        until_us: AT + 12,
                        ..ordinary
                    },
                    Some(authority),
                    true,
                ),
                3 => (
                    Plan {
                        state: Voice::Listening,
                        ..ordinary
                    },
                    Some(authority),
                    true,
                ),
                _ => (
                    Plan {
                        issued_us: AT + 13,
                        ..ordinary
                    },
                    Some(authority),
                    true,
                ),
            };
            gate.tick(Some(candidate), AT + 12, boot, current, allowed);
            assert!(gate.blocked, "ineligible ordinary frame {failure}");
            // Once output/readiness returns, even this ordinary frame is
            // consumed: it was issued at the loss boundary, not after it.
            gate.tick(Some(ordinary), AT + 13, boot, Some(authority), true);
            assert!(gate.blocked);
        }

        let ordinary = Plan {
            issued_us: AT + 20,
            read_us: AT + 20,
            ..ordinary
        };
        gate.tick(Some(ordinary), AT + 20, boot, Some(authority), true);
        assert!(!gate.blocked);
        for issued_us in [AT + 5, AT + 15, AT + 20] {
            assert_eq!(
                gate.tick(
                    Some(Plan {
                        issued_us,
                        read_us: AT + 21,
                        ..plan
                    }),
                    AT + 21,
                    boot,
                    Some(authority),
                    true
                ),
                None,
                "a cue predating or matching the rearming frame cannot replay"
            );
        }
        let cue = Plan {
            issued_us: AT + 22,
            read_us: AT + 22,
            ..plan
        };
        assert_eq!(
            gate.tick(Some(cue), AT + 22, boot, Some(authority), true),
            Some(1.0)
        );
    }

    #[test]
    fn reader_shutdown_is_woken_and_overlapping_readers_are_refused() {
        let root = std::env::temp_dir().join(format!(
            "ring-name-ack-{}-{}",
            std::process::id(),
            lamp_ipc::monotonic_us()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let boot = BootId::new([7; 16]).unwrap();
        let first = RingNameAck::on(&root, "boot", boot, false).unwrap();
        assert!(RingNameAck::on(&root, "boot", boot, false).is_err());
        let found = Arc::clone(&first.found);
        drop(first);
        assert!(found.stop.load(Ordering::Acquire));
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while READER_RUNNING.load(Ordering::Acquire) {
            assert!(std::time::Instant::now() < deadline, "reader did not exit");
            thread::sleep(Duration::from_millis(1));
        }
        let second = RingNameAck::on(&root, "boot", boot, false).unwrap();
        drop(second);
        while READER_RUNNING.load(Ordering::Acquire) {
            assert!(
                std::time::Instant::now() < deadline,
                "second reader did not exit"
            );
            thread::sleep(Duration::from_millis(1));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn no_switch_means_no_reader() {
        assert!(crate::ring_worker::Senses::default().name_ack.is_none());
        let worker = include_str!("ring_worker.rs");
        let start = worker.split("let name_ack = bus_root").nth(1).unwrap();
        assert!(
            start.find("lamp_body::name_ack::enabled()").unwrap()
                < start.find("RingNameAck::on").unwrap()
        );
    }

    struct Sink(Arc<Mutex<Vec<lamp_ring::EncodedFrame>>>);
    impl lamp_ring::FrameSink for Sink {
        fn write_frame(&mut self, frame: &lamp_ring::EncodedFrame) -> io::Result<()> {
            self.0.lock().unwrap().push(frame.clone());
            Ok(())
        }
    }
    struct Link {
        authority: Option<Snapshot>,
        reads: u8,
    }
    impl crate::ring_worker::RingLink for Link {
        fn receive_control(&mut self) -> io::Result<Option<crate::wire::Control>> {
            self.reads += 1;
            Ok(self
                .authority
                .take()
                .map(|snapshot| crate::wire::Control::Authority { snapshot })
                .or_else(|| (self.reads > 8).then_some(crate::wire::Control::Stop)))
        }
        fn receive_frame(&mut self) -> io::Result<Option<crate::ring_wire::RingFrame>> {
            Ok(None)
        }
        fn publish(&mut self, _: crate::wire::WorkerEvent) -> io::Result<()> {
            Ok(())
        }
    }
    #[test]
    fn coalesced_head_hold_release_is_consumed_by_the_real_worker() {
        // Counterfactuals prove this is cancellation, not a dark sink, a
        // missing plan, or final held state hiding an otherwise active cue.
        for (head_touch, retain_cancellation) in [(true, true), (true, false), (false, true)] {
            let now = lamp_ipc::monotonic_us();
            let (light, voice) = values(now);
            let (light, voice) = pair(&light, &voice);
            let plan = reader().read(&light, &voice, "boot", now, now).unwrap();
            let (boot, authority) = ready(now);
            let found = Arc::new(Found::default());
            *found.plan.lock().unwrap() = Some(plan);
            let mut gate = armed(plan, now, boot, authority);
            assert_eq!(
                gate.tick(Some(plan), now, boot, Some(authority), true),
                Some(1.0)
            );
            {
                let mut head = found.head.lock().unwrap();
                // The production intake's exact update function: both reads
                // precede the next output pass, leaving only release visible.
                head.observe(Some((10_000, now + 100_000)), now);
                head.observe(None, now);
                assert!(head.held.is_none());
                if !retain_cancellation {
                    head.cancelled_at = None;
                }
            }
            let ack = RingNameAck {
                found,
                gate,
                head_touch,
                thread: None,
            };
            assert_eq!(ack.hand(now), head_touch.then_some(None));
            let frames = Arc::new(Mutex::new(Vec::new()));
            crate::ring_worker::run_with_sink_senses(
                Link {
                    authority: Some(authority),
                    reads: 0,
                },
                boot,
                Sink(frames.clone()),
                Some(40),
                crate::ring_worker::Senses {
                    name_ack: Some(ack),
                    ..Default::default()
                },
            )
            .unwrap();
            let frames = frames.lock().unwrap();
            assert!(frames.iter().any(|frame| frame.peak() > 0));
            let brightened = frames.iter().any(|frame| frame.peak() > 2);
            assert_eq!(
                brightened,
                !(head_touch && retain_cancellation),
                "head_touch={head_touch}, retain_cancellation={retain_cancellation}",
            );
        }
    }

    #[test]
    fn validated_cue_reaches_the_real_worker_and_guarded_sink() {
        let now = lamp_ipc::monotonic_us();
        let (light, voice) = values(now);
        let (light, voice) = pair(&light, &voice);
        let plan = reader().read(&light, &voice, "boot", now, now).unwrap();
        let (boot, authority) = ready(now);
        let found = Arc::new(Found::default());
        *found.plan.lock().unwrap() = Some(plan);
        let ack = RingNameAck {
            found,
            gate: armed(plan, now, boot, authority),
            head_touch: false,
            thread: None,
        };
        let frames = Arc::new(Mutex::new(Vec::new()));
        crate::ring_worker::run_with_sink_senses(
            Link {
                authority: Some(authority),
                reads: 0,
            },
            boot,
            Sink(frames.clone()),
            Some(40),
            crate::ring_worker::Senses {
                name_ack: Some(ack),
                ..Default::default()
            },
        )
        .unwrap();
        let frames = frames.lock().unwrap();
        // The ordinary first step at level one is at most two channels;
        // this actual guarded write carries the cue's added headroom.
        // Check the range instead of a wall-clock-dependent breath pattern.
        assert!(frames.iter().any(|frame| frame.peak() > 2));
        assert!(frames.iter().all(|frame| frame.peak() <= 5));
    }
}
