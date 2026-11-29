//! Optional capture-dated, one-episode face turn. All targets still pass
//! through the body's sole writer and its ordinary safety checks.
use crate::gaze::{Gaze, Looking};
use crate::gesture::Mood;
use lamp_bus::{Bus, Message, Subscriber};
use lamp_msgs::{
    CallAdmission, CallAdmissionEvent, CallStream, CameraClosed, FaceEpoch, FaceEvidence,
    MicrophonePrivacy,
};
use serde::Deserialize;
use std::path::Path;
use std::{io, time::Duration};

pub const ENVIRONMENT: &str = "LAMP_FACE_TURN";
pub const BINDING_ENVIRONMENT: &str = "LAMP_FACE_TURN_BINDING";
const AGE_US: u64 = 500_000;

/// Explicit measured binding. There is no product default or calibration file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub unit: String,
    pub measured_at: String,
    pub calibration_id: String,
    pub camera_binding: String,
    pub device: String,
    /// The exact configured five-joint standing pose, in body's pose order.
    pub standing_pose: [u16; 5],
    pub pitch: u16,
    pub pitch_bounds: [u16; 2],
    pub yaw_bounds: [u16; 2],
    /// Measured signed counts from the image's right edge to its centre.
    pub yaw_mapping: i16,
}
impl Binding {
    pub fn check(&self) -> bool {
        [
            &self.unit,
            &self.measured_at,
            &self.calibration_id,
            &self.camera_binding,
            &self.device,
        ]
        .iter()
        .all(|s| !s.trim().is_empty() && s.len() <= 256)
            && self.standing_pose.into_iter().all(|n| n <= 4095)
            && [self.pitch_bounds, self.yaw_bounds]
                .into_iter()
                .all(|[a, b]| a < b && b <= 4095)
            && (self.pitch_bounds[0]..=self.pitch_bounds[1]).contains(&self.pitch)
            && self.yaw_mapping != 0
            && self.yaw_mapping.unsigned_abs() <= 900
    }
}
#[derive(Clone, Copy, Debug)]
struct Calibration {
    pitch: f32,
    pitch_bounds: [f32; 2],
    yaw_bounds: [f32; 2],
    mapping: i16,
}
impl From<&Binding> for Calibration {
    fn from(b: &Binding) -> Self {
        Self {
            pitch: b.pitch.into(),
            pitch_bounds: b.pitch_bounds.map(f32::from),
            yaw_bounds: b.yaw_bounds.map(f32::from),
            mapping: b.yaw_mapping,
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub enabled: bool,
    host_clock: bool,
    now_us: u64,
    privacy_until: u64,
    epoch_until: u64,
    calibration: Option<Calibration>,
    call: Option<(u64, u64, u64, CallAdmissionEvent)>,
    epoch: u64,
    face: Option<(u64, u64, f32)>,
    cancel: bool,
}
impl Input {
    /// Sample the live kernel clock at the actual writer. Replays instead
    /// advance their injected timestamp by the simulated writer's elapsed time.
    pub fn at_writer(mut self, elapsed: Duration) -> Self {
        if !self.enabled {
            return self;
        }
        let now = if self.host_clock {
            lamp_ipc::monotonic_us()
        } else {
            self.now_us
                .saturating_add(elapsed.as_micros().try_into().unwrap_or(u64::MAX))
        };
        self.cancel |= now < self.now_us;
        self.now_us = now;
        self.cancel |= self.now_us >= self.privacy_until || self.now_us >= self.epoch_until;
        self
    }
    pub const OFF: Self = Self {
        enabled: false,
        host_clock: false,
        now_us: 0,
        privacy_until: 0,
        epoch_until: 0,
        calibration: None,
        call: None,
        epoch: 0,
        face: None,
        cancel: false,
    };
    /// The enabled path without a live calibrated input never asks for motion.
    pub const UNAVAILABLE: Self = Self {
        enabled: true,
        host_clock: false,
        now_us: 0,
        privacy_until: 0,
        epoch_until: 0,
        calibration: None,
        call: None,
        epoch: 0,
        face: None,
        cancel: true,
    };
}
/// A read of the actual final writer's envelope, never an authority grant.
#[derive(Clone, Copy, Debug)]
pub struct Envelope {
    pub safe: bool,
    pub settled: bool,
    pub current: [f32; 2],
    /// Last safe commanded goals; terminal episodes hold these, not home.
    pub hold: [f32; 2],
    pub home_yaw: f32,
    pub low: [f32; 2],
    pub high: [f32; 2],
}
#[derive(Clone, Copy)]
struct Active {
    request: u64,
    first_written: bool,
    started_us: u64,
    admitted_us: u64,
    epoch: u64,
    initial: [f32; 2],
    target: [f32; 2],
    motion_started: bool,
    yaw_taken: bool,
    yaw_capture_us: Option<u64>,
    yaw_written: bool,
}
struct Attention {
    request: u64,
    rose_to_call: bool,
    rise_yaw_used: bool,
    admitted_us: u64,
    epoch: u64,
    was_talking: bool,
    saw_face: bool,
}

#[derive(Default)]
pub struct Episode {
    attention: Option<Attention>,
    release_hold: bool,
    seen_call: Option<(u64, u64)>,
    active: Option<Active>,
    terminal: Option<[f32; 2]>,
    yielded: bool,
    admitted: Option<(u64, u64, u64)>,
    usable: Option<(u64, u64, u64)>,
    first_goal: Option<(u64, u64, u64)>,
}
impl Episode {
    pub fn owns_gaze(&self) -> bool {
        self.active.is_some() || self.terminal.is_some()
    }
    /// Keep one caller in control of the visual correction. The ordinary
    /// rise and the other owners still operate their usual pose and joints.
    pub fn directs_gaze(&self, input: Input) -> bool {
        self.owns_gaze()
            || self.attention.is_some()
            || (input.enabled
                && !input.cancel
                && input.calibration.is_some()
                && input
                    .call
                    .is_some_and(|(_, _, _, event)| event == CallAdmissionEvent::HeyLamp))
    }
    pub fn holding(&self) -> bool {
        self.terminal.is_some()
    }
    fn retire(&mut self, envelope: Envelope) {
        if self.active.is_some() || self.terminal.is_some() {
            self.active = None;
            self.terminal = Some(envelope.hold);
        }
    }
    /// Only successful writes can acknowledge a newly chosen yaw target.
    pub fn note_written(&mut self, previous: [u16; 2], goals: [u16; 2], input: Input) {
        if let Some(active) = self.active.as_mut() {
            if previous != goals && !active.first_written {
                self.first_goal = Some((active.request, active.admitted_us, input.now_us));
                active.first_written = true;
            }
            if active.yaw_taken {
                active.yaw_written |= (f32::from(goals[1]) - active.initial[1]).abs() > 1.0;
            }
        }
    }
    /// Emit at most three timestamp pairs per episode, after the writer. A
    /// successful goal is distinct from the first movement an encoder shows.
    pub fn journal(&mut self) {
        for (event, sample) in [
            ("accepted", self.admitted.take()),
            ("usable_yaw", self.usable.take()),
            ("first_goal_written", self.first_goal.take()),
        ] {
            if let Some((request, source, at)) = sample {
                eprintln!(
                    "lamp-body: caller gaze {event} request={request} source_us={source} at_us={at}"
                );
            }
        }
    }
    /// Last check immediately before a goal write, after any serial I/O.
    pub fn retire_if_expired(&mut self, input: Input, hold: [f32; 2]) -> bool {
        if self.active.is_some_and(|active| {
            input.cancel
                || input.now_us < active.started_us
                || input.now_us - active.started_us >= AGE_US
                || (!active.yaw_written
                    && active
                        .yaw_capture_us
                        .is_some_and(|at| input.now_us.saturating_sub(at) > 100_000))
        }) {
            self.active = None;
            self.terminal = Some(hold);
            true
        } else {
            false
        }
    }
    /// Keep a spoken call's acquired heading through Thinking. If the ordinary
    /// rise acquired a face while listening, it can use its one visual correction
    /// when safe standing is reached. An upright pitch never gets a second turn.
    pub fn step_for_mood(
        &mut self,
        input: Input,
        envelope: Envelope,
        mood: Mood,
        free: bool,
        rising: bool,
    ) -> Option<[f32; 2]> {
        if self.release_hold {
            self.terminal = None;
            self.release_hold = false;
        }
        let spoken = input.call.filter(|(_, id, _, event)| {
            *event == CallAdmissionEvent::HeyLamp
                && self.seen_call.is_none_or(|(prior, _)| *id > prior)
        });
        if let Some((admitted_us, request, _, _)) = spoken
            && free
            && input.enabled
            && !input.cancel
            && input.epoch != 0
            && input.calibration.is_some()
            && admitted_us <= input.now_us
            && input.now_us - admitted_us < AGE_US
        {
            self.attention = Some(Attention {
                request,
                rose_to_call: rising,
                rise_yaw_used: false,
                admitted_us,
                epoch: input.epoch,
                was_talking: false,
                saw_face: false,
            });
        }
        let talking = matches!(mood, Mood::Listening | Mood::Thinking);
        let fenced = !free
            || input.cancel
            || !input.enabled
            || input
                .call
                .is_some_and(|(_, _, _, event)| event != CallAdmissionEvent::HeyLamp);
        let ended = self.attention.as_ref().is_some_and(|call| {
            fenced
                || call.epoch != input.epoch
                || (call.was_talking && !talking)
                || ((!call.was_talking || (call.rose_to_call && !call.rise_yaw_used))
                    && input.now_us.saturating_sub(call.admitted_us)
                        >= crate::body::CALLED_EVERY.as_micros() as u64)
        });
        if ended {
            self.attention = None;
            let owned = self.owns_gaze();
            self.active = None;
            self.terminal = (owned && free && input.enabled).then_some(envelope.hold);
            self.release_hold = self.terminal.is_some();
            return self.terminal.filter(|_| envelope.safe);
        }
        if let Some(call) = self.attention.as_mut() {
            call.was_talking |= talking;
            let visible = input.face.is_some_and(|(at, epoch, _)| {
                epoch == call.epoch
                    && at > call.admitted_us
                    && at <= input.now_us
                    && input.now_us - at < AGE_US
            });
            // Ordinary listening may have acquired the face during the natural rise.
            if mood == Mood::Listening {
                call.saw_face = visible;
            } else if !visible {
                call.saw_face = false;
            }
            if (mood == Mood::Thinking || (call.rose_to_call && mood == Mood::Listening))
                && call.saw_face
                && visible
                && envelope.safe
                && envelope.settled
                && self.active.is_none()
                && self.terminal.is_none()
            {
                if call.rose_to_call
                    && !call.rise_yaw_used
                    && let (Some((capture, _, x)), Some(calibration)) =
                        (input.face, input.calibration)
                    && input.now_us - capture <= 100_000
                {
                    // The ordinary rise supplies pitch. Complete only its first
                    // visual yaw from a current exposure, never replay admission.
                    let looking = Looking::new([calibration.mapping, 0], [250, 0]).ok()?;
                    let correction = Gaze::new(looking).toward_face(x);
                    let low = envelope.low[1]
                        .max(calibration.yaw_bounds[0])
                        .max(envelope.home_yaw - 250.0);
                    let high = envelope.high[1]
                        .min(calibration.yaw_bounds[1])
                        .min(envelope.home_yaw + 250.0);
                    if low <= high
                        && (low..=high).contains(&envelope.hold[1])
                        && (calibration.pitch_bounds[0]..=calibration.pitch_bounds[1])
                            .contains(&envelope.hold[0])
                    {
                        let yaw = (envelope.hold[1] + correction).clamp(low, high);
                        self.usable = Some((call.request, capture, input.now_us));
                        if (yaw - envelope.hold[1]).abs() > 1.0 {
                            self.admitted = Some((call.request, call.admitted_us, input.now_us));
                            self.active = Some(Active {
                                request: call.request,
                                first_written: false,
                                started_us: input.now_us,
                                admitted_us: call.admitted_us,
                                epoch: call.epoch,
                                initial: envelope.current,
                                target: [envelope.hold[0], yaw],
                                motion_started: false,
                                yaw_taken: true,
                                yaw_capture_us: Some(capture),
                                yaw_written: false,
                            });
                        }
                    }
                    call.rise_yaw_used = true;
                }
                if self.active.is_none() && (!call.rose_to_call || call.rise_yaw_used) {
                    self.terminal = Some(envelope.hold);
                }
            }
        }
        self.step(input, envelope)
    }

    pub fn attending_while_thinking(&self, input: Input) -> bool {
        self.attention.as_ref().is_some_and(|call| {
            self.owns_gaze()
                && !input.cancel
                && input.face.is_some_and(|(at, epoch, _)| {
                    epoch == call.epoch
                        && at > call.admitted_us
                        && at <= input.now_us
                        && input.now_us - at < AGE_US
                })
        })
    }

    pub fn step(&mut self, input: Input, envelope: Envelope) -> Option<[f32; 2]> {
        if self.yielded && input.enabled && envelope.safe {
            if self.terminal.is_some() {
                self.terminal = Some(envelope.hold);
            }
            self.yielded = false;
        }
        let new_call = input.call.filter(|(_, request, sequence, event)| {
            self.seen_call.is_none_or(|(last, seq)| {
                *sequence > seq && (*event == CallAdmissionEvent::Cancelled || *request > last)
            })
        });
        if let Some((_, request, sequence, _)) = new_call {
            self.seen_call = Some((request, sequence));
            self.retire(envelope);
        }
        if !input.enabled || input.cancel || !envelope.safe {
            self.retire(envelope);
            self.yielded |= !input.enabled || !envelope.safe;
            // An owner or safety gate keeps authority. Once it lets go,
            // hold its latest safe pose, never an earlier experimental pose.
            return (envelope.safe && input.enabled)
                .then_some(self.terminal)
                .flatten();
        }
        let Some(calibration) = input.calibration else {
            self.retire(envelope);
            return self.terminal;
        };
        let pitch_low = envelope.low[0].max(calibration.pitch_bounds[0]);
        let pitch_high = envelope.high[0].min(calibration.pitch_bounds[1]);
        let yaw_low = envelope.low[1]
            .max(calibration.yaw_bounds[0])
            .max(envelope.home_yaw - 250.0);
        let yaw_high = envelope.high[1]
            .min(calibration.yaw_bounds[1])
            .min(envelope.home_yaw + 250.0);
        if ![
            pitch_low,
            pitch_high,
            yaw_low,
            yaw_high,
            envelope.current[0],
            envelope.current[1],
        ]
        .into_iter()
        .all(f32::is_finite)
            || pitch_low > pitch_high
            || yaw_low > yaw_high
            || !(pitch_low..=pitch_high).contains(&calibration.pitch)
            || !(pitch_low..=pitch_high).contains(&envelope.current[0])
            || !(yaw_low..=yaw_high).contains(&envelope.current[1])
        {
            self.retire(envelope);
            return self.terminal;
        }
        if let Some((at_us, request, _, event)) = new_call
            && event == CallAdmissionEvent::HeyLamp
            && envelope.settled
            && input.epoch != 0
            && at_us <= input.now_us
            && input.now_us - at_us < AGE_US
        {
            self.terminal = None;
            self.admitted = Some((request, at_us, input.now_us));
            self.active = Some(Active {
                request,
                first_written: false,
                started_us: at_us,
                admitted_us: at_us,
                epoch: input.epoch,
                initial: envelope.current,
                target: [calibration.pitch, envelope.current[1]],
                motion_started: false,
                yaw_taken: false,
                yaw_capture_us: None,
                yaw_written: false,
            });
        }
        let Some(active) = self.active.as_mut() else {
            return self.terminal;
        };
        active.motion_started |= !envelope.settled
            || active
                .initial
                .iter()
                .zip(envelope.current)
                .any(|(a, b)| (*a - b).abs() > 1.0);
        if active.epoch != input.epoch
            || input.now_us < active.started_us
            || input.now_us - active.started_us >= AGE_US
            || (active.motion_started && envelope.settled)
            || !(yaw_low..=yaw_high).contains(&active.target[1])
        {
            self.retire(envelope);
            return self.terminal;
        }
        // Exactly one target while the initial pitch is still moving.
        // A face arriving at or after the first settle can never start a
        // second turn; expiry also holds the last safe goal instead of home.
        if !active.yaw_taken
            && ((active.motion_started && !envelope.settled)
                || (!active.motion_started && (active.initial[0] - active.target[0]).abs() <= 1.0))
            && let Some((at_us, epoch, x)) = input.face
            && epoch == active.epoch
            && at_us > active.admitted_us
            && at_us <= input.now_us
            && input.now_us - at_us <= 100_000
        {
            let looking = Looking::new([calibration.mapping, 0], [250, 0]).ok()?;
            active.target[1] =
                (active.target[1] + Gaze::new(looking).toward_face(x)).clamp(yaw_low, yaw_high);
            self.usable = Some((active.request, at_us, input.now_us));
            active.yaw_taken = true;
            active.yaw_capture_us = Some(at_us);
            active.yaw_written = (active.target[1] - active.initial[1]).abs() <= 1.0;
            if !active.motion_started
                && active
                    .target
                    .iter()
                    .zip(envelope.current)
                    .all(|(a, b)| (*a - b).abs() <= 1.0)
            {
                self.retire(envelope);
                return self.terminal;
            }
        }
        Some(active.target)
    }
}
fn generation(epoch: &str) -> Option<(&str, u64)> {
    let (boot, number) = epoch.rsplit_once('/')?;
    Some((boot, number.parse().ok()?))
}

fn next(subscriber: &mut Subscriber, failed: &mut bool) -> Option<Message> {
    match subscriber.recv(Duration::ZERO) {
        Ok(value) => value,
        Err(_) => {
            *failed = true;
            None
        }
    }
}
/// Bounded nonblocking reads. A restarted source is pinned out until body
/// restarts; a camera generation change retires the previous pending turn.
pub struct Inbox {
    bus: Bus,
    privacy: Subscriber,
    epochs: Subscriber,
    lifecycle: Option<(String, u64, u64, String, bool)>,
    expected_camera: Option<String>,
    camera_matches: bool,
    camera_opened_us: u64,
    camera_epoch: u64,
    privacy_stream: Option<(String, u64, u64, u64, String)>,
    privacy_until: u64,
    camera_closed: bool,
    last_capture_us: u64,
    calls: Subscriber,
    faces: Subscriber,
    closed: Subscriber,
    clock: String,
    calibration: Option<Calibration>,
    voice: CallStream,
    eyes: Option<(String, u64, u64)>,
    latest: Option<(u64, u64, f32)>,
    closed_at: u64,
    failed: bool,
}
impl Inbox {
    /// Startup only: all file I/O and calibration parsing precede the motor loop.
    pub fn from_environment(
        unit: &str,
        device: &Path,
        standing_pose: Option<[u16; 5]>,
    ) -> Option<Self> {
        if std::env::var(ENVIRONMENT).ok().as_deref() != Some("on") {
            return None;
        }
        let binding = (|| -> Option<Binding> {
            let path = std::env::var_os(BINDING_ENVIRONMENT)?;
            let path = Path::new(&path);
            if !path.is_absolute() || std::fs::metadata(path).ok()?.len() > 16_384 {
                return None;
            }
            let value: Binding = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
            (value.check()
                && value.unit == unit
                && Path::new(&value.device) == device
                && Some(value.standing_pose) == standing_pose)
                .then_some(value)
        })();
        if binding.is_none() {
            eprintln!(
                "lamp-body: face turn has no matching measured unit binding; no fallback motion"
            );
        }
        let result = Bus::from_environment().and_then(|bus| Self::on(&bus, binding));
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                eprintln!("lamp-body: face turn unavailable: {error}");
                None
            }
        }
    }
    pub fn on(bus: &Bus, binding: Option<Binding>) -> io::Result<Self> {
        if binding.as_ref().is_some_and(|b| !b.check()) {
            return Err(io::Error::other("invalid measured face-turn binding"));
        }
        Ok(Self {
            bus: bus.clone(),
            epochs: bus.subscribe_typed(FaceEpoch::TOPIC, "body", FaceEpoch::TYPE)?,
            lifecycle: None,
            expected_camera: binding.as_ref().map(|b| b.camera_binding.clone()),
            camera_matches: false,
            camera_opened_us: 0,
            camera_epoch: 0,
            privacy: bus.subscribe_typed(
                MicrophonePrivacy::TOPIC,
                "body",
                MicrophonePrivacy::TYPE,
            )?,
            privacy_stream: None,
            privacy_until: 0,
            camera_closed: true,
            last_capture_us: 0,
            calls: bus.subscribe_typed(CallAdmission::TOPIC, "body", CallAdmission::TYPE)?,
            faces: bus.subscribe_typed(FaceEvidence::TOPIC, "body", FaceEvidence::TYPE)?,
            closed: bus.subscribe_typed(CameraClosed::TOPIC, "body", CameraClosed::TYPE)?,
            clock: bus
                .this_boot()
                .ok_or_else(|| io::Error::other("face turn needs host clock"))?
                .into(),
            calibration: binding.as_ref().map(Calibration::from),
            voice: CallStream::default(),
            eyes: None,
            latest: None,
            closed_at: 0,
            failed: false,
        })
    }
    pub fn poll_live(&mut self) -> Input {
        let mut input = self.poll(lamp_ipc::monotonic_us());
        input.host_clock = true;
        input
    }
    pub fn poll(&mut self, now_us: u64) -> Input {
        let mut input = Input {
            enabled: true,
            now_us,
            calibration: self.calibration,
            ..Input::default()
        };
        for _ in 0..8 {
            let Some(m) = next(&mut self.privacy, &mut self.failed) else {
                break;
            };
            let Ok(lease) =
                MicrophonePrivacy::from_message(&m, &self.clock, now_us, self.bus.now().unix_ms)
            else {
                self.privacy_until = 0;
                input.cancel = true;
                continue;
            };
            if m.gap > 0 {
                self.failed = true;
            }
            if let Some((boot, seq, at, generation, controller)) = &self.privacy_stream {
                if *boot != m.header.boot
                    || lease.stamp.sequence <= *seq
                    || lease.stamp.at_us < *at
                    || lease.microphone_generation < *generation
                    || lease.controller_boot != *controller
                {
                    self.failed = true;
                }
                if lease.microphone_generation != *generation {
                    input.cancel = true;
                }
            }
            self.privacy_stream = Some((
                m.header.boot,
                lease.stamp.sequence,
                lease.stamp.at_us,
                lease.microphone_generation,
                lease.controller_boot,
            ));
            self.privacy_until = if lease.permitted {
                lease.expires_at_us
            } else {
                0
            };
            input.cancel |= !lease.permitted;
        }
        for _ in 0..8 {
            let Some(m) = next(&mut self.closed, &mut self.failed) else {
                break;
            };
            if m.header.source == "eyes" && m.parse::<CameraClosed>().is_ok() {
                self.closed_at = now_us;
                self.camera_closed = true;
                self.latest = None;
                input.cancel = true;
            }
        }
        for _ in 0..8 {
            let Some(m) = next(&mut self.epochs, &mut self.failed) else {
                break;
            };
            let Ok(epoch) = m.parse::<FaceEpoch>() else {
                self.failed = true;
                continue;
            };
            if epoch.check().is_err()
                || m.header.source != "eyes"
                || m.header.clock.as_deref() != Some(&self.clock)
                || epoch.stamp.clock_id != self.clock
                || epoch.stamp.sequence != m.header.seq
                || epoch.stamp.at_us != m.header.at_us
                || epoch.stamp.at_us > now_us
                || m.gap > 0
            {
                self.failed = true;
                continue;
            }
            let Some((source, number)) = generation(&epoch.eyes_epoch) else {
                self.failed = true;
                continue;
            };
            let matches = self.expected_camera.as_deref() == Some(&epoch.camera_binding);
            if let Some((boot, sequence, at, reference, open)) = &self.lifecycle {
                if generation(reference)
                    .is_none_or(|(prior_source, prior)| prior_source != source || number < prior)
                    || (*reference == epoch.eyes_epoch && self.camera_matches != matches)
                {
                    self.failed = true;
                }
                if *boot != m.header.boot
                    || epoch.stamp.sequence <= *sequence
                    || epoch.stamp.at_us < *at
                {
                    self.failed = true;
                }
                if *reference != epoch.eyes_epoch || *open != epoch.open {
                    input.cancel = true;
                    self.latest = None;
                    self.camera_closed = true;
                }
                if !*open && epoch.open && *reference == epoch.eyes_epoch {
                    self.failed = true;
                }
            }
            self.camera_matches = matches;
            if !epoch.open || !matches {
                self.closed_at = self.closed_at.max(epoch.stamp.at_us);
                self.camera_closed = true;
                self.latest = None;
                input.cancel = true;
            }
            let opened = epoch.opened_us.unwrap_or(epoch.stamp.at_us);
            if let Some((_, _, _, reference, was_open)) = &self.lifecycle
                && *was_open
                && epoch.open
                && *reference == epoch.eyes_epoch
                && self.camera_opened_us != opened
            {
                self.failed = true;
            }
            self.camera_opened_us = opened;
            if epoch.open
                && matches
                && epoch.opened_us.is_some()
                && opened > self.closed_at
                && now_us - epoch.stamp.at_us < AGE_US
            {
                self.camera_closed = false;
                self.camera_epoch = number;
                self.last_capture_us = self.last_capture_us.max(epoch.stamp.at_us);
            }
            self.lifecycle = Some((
                m.header.boot,
                epoch.stamp.sequence,
                epoch.stamp.at_us,
                epoch.eyes_epoch,
                epoch.open,
            ));
        }
        for _ in 0..8 {
            let Some(m) = next(&mut self.faces, &mut self.failed) else {
                break;
            };
            let Ok(face) = m.parse::<FaceEvidence>() else {
                input.cancel = true;
                continue;
            };
            if m.gap > 0 {
                input.cancel = true;
            }
            if m.expired
                || m.header.clock.as_deref() != Some(&self.clock)
                || !face.current_at(&m.header.source, &m.header.boot, &self.clock, now_us)
                || face.ready_us.saturating_sub(face.capture.at_us) > 100_000
            {
                input.cancel = true;
                continue;
            }
            if !self.camera_matches
                || !self
                    .lifecycle
                    .as_ref()
                    .is_some_and(|(_, _, _, reference, open)| {
                        *open
                            && *reference == face.eyes_epoch
                            && self.camera_opened_us == face.epoch_started_us
                    })
            {
                input.cancel = true;
                continue;
            }
            let Some((_, epoch)) = generation(&face.eyes_epoch) else {
                input.cancel = true;
                continue;
            };
            if let Some((boot, prior, seq)) = &self.eyes {
                if *boot != m.header.boot {
                    self.failed = true;
                }
                if epoch < *prior || (epoch == *prior && face.capture.sequence <= *seq) {
                    input.cancel = true;
                    continue;
                }
                if epoch != *prior {
                    input.cancel = true;
                    self.latest = None;
                }
            }
            if self.camera_closed {
                let new_epoch = self
                    .eyes
                    .as_ref()
                    .is_none_or(|(_, previous, _)| epoch > *previous);
                if !new_epoch || face.epoch_started_us <= self.closed_at {
                    input.cancel = true;
                    continue;
                }
                self.camera_closed = false;
            }
            self.camera_epoch = epoch;
            self.last_capture_us = self.last_capture_us.max(face.capture.at_us);
            self.eyes = Some((m.header.boot, epoch, face.capture.sequence));
            self.latest = face
                .face
                .filter(|_| face.face_count == 1 && face.capture.at_us > self.closed_at)
                .map(|f| (face.capture.at_us, epoch, f.x * 2.0 - 1.0));
        }
        for _ in 0..8 {
            let Some(m) = next(&mut self.calls, &mut self.failed) else {
                break;
            };
            match self.voice.take(&m, &self.clock, now_us) {
                Ok(Some(call)) => {
                    input.call = Some((
                        call.stamp.at_us,
                        call.request,
                        call.stamp.sequence,
                        call.event,
                    ));
                }
                Ok(None) => {}
                Err(_) => input.cancel = true,
            }
        }
        // A bounded drain must be complete before acting. An unread ninth
        // event might be a stop/new call; permanently disable this observer
        // on overload instead of briefly acting on an older admission.
        for subscriber in [
            &mut self.closed,
            &mut self.faces,
            &mut self.calls,
            &mut self.privacy,
            &mut self.epochs,
        ] {
            if !matches!(subscriber.recv(Duration::ZERO), Ok(None)) {
                self.failed = true;
            }
        }
        input.epoch = self.camera_epoch;
        input.face = self.latest;
        input.privacy_until = self.privacy_until;
        input.epoch_until = self.last_capture_us.saturating_add(AGE_US);
        input.cancel |= self.failed
            || self.camera_closed
            || !self
                .lifecycle
                .as_ref()
                .is_some_and(|(_, _, _, _, open)| *open)
            || now_us >= self.privacy_until
            || now_us.saturating_sub(self.last_capture_us) >= AGE_US;
        input
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn envelope() -> Envelope {
        Envelope {
            safe: true,
            settled: true,
            current: [1000.0, 2000.0],
            hold: [1000.0, 2000.0],
            home_yaw: 2000.0,
            low: [900.0, 1800.0],
            high: [1200.0, 2200.0],
        }
    }
    fn input() -> Input {
        Input {
            enabled: true,
            host_clock: false,
            now_us: 100_000,
            privacy_until: 600_000,
            epoch_until: 600_000,
            calibration: Some(Calibration {
                pitch: 1100.0,
                pitch_bounds: [900.0, 1200.0],
                yaw_bounds: [1800.0, 2200.0],
                mapping: 100,
            }),
            call: Some((100_000, 1, 1, CallAdmissionEvent::HeyLamp)),
            epoch: 1,
            face: None,
            cancel: false,
        }
    }
    #[test]
    fn face_turn_keeps_the_acquired_heading_through_thinking_after_a_folded_start() {
        let mut episode = Episode::default();
        let folded = Envelope {
            safe: false,
            settled: false,
            ..envelope()
        };
        let base = input();
        assert!(
            episode
                .step_for_mood(base, folded, Mood::Listening, true, true)
                .is_none()
        );

        // The ordinary rise, independent of this switch, has brought the
        // caller into view. The 500 ms motion window has already expired.
        let visible = |now| Input {
            now_us: now,
            call: None,
            face: Some((now - 1, base.epoch, 0.05)),
            privacy_until: now + 50_000,
            epoch_until: now + AGE_US,
            ..base
        };
        let standing = Envelope {
            current: [1030.0, 1980.0],
            hold: [1030.0, 1980.0],
            ..envelope()
        };
        assert!(
            episode
                .step_for_mood(visible(5_900_000), folded, Mood::Listening, true, false)
                .is_none()
        );
        for now in [6_100_000, 7_000_000, 9_000_000] {
            assert_eq!(
                episode.step_for_mood(visible(now), standing, Mood::Thinking, true, false),
                Some(standing.hold)
            );
            assert!(episode.attending_while_thinking(visible(now)));
            assert!(
                episode.active.is_none(),
                "no late pitch, yaw or second motion"
            );
        }
        assert!(
            episode
                .step_for_mood(visible(9_000_001), folded, Mood::Thinking, false, false)
                .is_none()
        );
        assert!(
            episode
                .step_for_mood(visible(9_000_002), standing, Mood::Thinking, true, false)
                .is_none()
        );
    }

    #[test]
    fn face_turn_folded_listening_gaze_can_finish_one_yaw_in_thinking() {
        let base = input();
        let folded = Envelope {
            safe: false,
            settled: false,
            ..envelope()
        };
        let standing = Envelope {
            current: [1030.0, 1980.0],
            hold: [1030.0, 1980.0],
            ..envelope()
        };
        for already_turned in [false, true] {
            let mut e = Episode::default();
            assert!(
                e.step_for_mood(base, folded, Mood::Listening, true, true)
                    .is_none()
            );
            let visible = |now, x| Input {
                call: None,
                now_us: now,
                face: Some((now - 5_000, 1, x)),
                privacy_until: now + 50_000,
                epoch_until: now + AGE_US,
                ..base
            };
            e.step_for_mood(
                visible(5_900_000, -0.6),
                folded,
                Mood::Listening,
                true,
                true,
            );
            assert!(e.directs_gaze(visible(5_900_000, -0.6)));
            let prior = already_turned.then(|| {
                e.step_for_mood(
                    visible(5_970_000, -0.6),
                    standing,
                    Mood::Listening,
                    true,
                    false,
                )
                .unwrap()
            });
            let target = e
                .step_for_mood(
                    visible(6_000_000, if already_turned { 0.8 } else { -0.6 }),
                    standing,
                    Mood::Thinking,
                    true,
                    false,
                )
                .unwrap();
            assert_eq!(target[0], standing.hold[0]);
            assert!(target[1] < standing.hold[1]);
            if let Some(prior) = prior {
                assert_eq!(target, prior);
            }
            assert!(e.attending_while_thinking(visible(6_000_000, -0.6)));
            let moving = Envelope {
                settled: false,
                ..standing
            };
            assert_eq!(
                e.step_for_mood(visible(6_030_000, 0.8), moving, Mood::Thinking, true, false),
                Some(target)
            );
            let arrived = Envelope {
                current: target,
                hold: target,
                ..standing
            };
            assert_eq!(
                e.step_for_mood(
                    visible(6_080_000, 0.8),
                    arrived,
                    Mood::Thinking,
                    true,
                    false
                ),
                Some(target)
            );
            assert!(e.holding());
            e.step_for_mood(
                visible(8_000_000, -0.8),
                arrived,
                Mood::Speaking,
                true,
                false,
            );
            assert!(
                e.step_for_mood(
                    visible(8_050_000, -0.8),
                    arrived,
                    Mood::Speaking,
                    true,
                    false
                )
                .is_none()
            );
        }
    }

    #[test]
    fn face_turn_thinking_requires_this_spoken_call_and_yields_at_the_end_of_its_mood() {
        let base = input();
        for start in [
            Input::OFF,
            Input { call: None, ..base },
            Input {
                call: Some((base.now_us, 1, 1, CallAdmissionEvent::OtherCall)),
                ..base
            },
            Input {
                calibration: None,
                ..base
            },
        ] {
            let mut episode = Episode::default();
            assert!(
                episode
                    .step_for_mood(start, envelope(), Mood::Listening, true, false)
                    .is_none()
            );
            let look = Input {
                call: None,
                face: Some((109_000, 1, 0.8)),
                now_us: 110_000,
                ..base
            };
            assert!(
                episode
                    .step_for_mood(look, envelope(), Mood::Thinking, true, false)
                    .is_none()
            );
            assert!(!episode.attending_while_thinking(look));
        }
        for end in [Mood::Speaking, Mood::Resting] {
            let mut episode = Episode::default();
            assert!(
                episode
                    .step_for_mood(base, envelope(), Mood::Listening, true, false)
                    .is_some()
            );
            let next = Input {
                now_us: 110_000,
                call: None,
                ..base
            };
            episode.step_for_mood(next, envelope(), end, true, false);
            assert!(
                episode
                    .step_for_mood(next, envelope(), end, true, false)
                    .is_none()
            );
            assert!(!episode.owns_gaze());
        }
    }

    #[test]
    fn face_turn_duplicate_request_cannot_restart_and_a_centered_face_keeps_yaw() {
        let base = input();
        let mut episode = Episode::default();
        episode.step(base, envelope());
        let moving = Envelope {
            settled: false,
            current: [1040.0, 2000.0],
            ..envelope()
        };
        let face = Input {
            now_us: 120_000,
            call: None,
            face: Some((119_000, 1, 0.12)),
            ..base
        };
        assert_eq!(episode.step(face, moving), Some([1100.0, 2000.0]));
        let done = Envelope {
            current: [1100.0, 2000.0],
            hold: [1100.0, 2000.0],
            ..envelope()
        };
        assert_eq!(episode.step(face, done), Some(done.hold));
        let duplicate = Input {
            call: Some((150_000, 1, 2, CallAdmissionEvent::HeyLamp)),
            now_us: 160_000,
            face: Some((155_000, 1, -0.8)),
            ..base
        };
        assert_eq!(episode.step(duplicate, done), Some(done.hold));
        assert!(episode.holding());
    }

    #[test]
    fn no_binding_no_epoch_unsafe_and_other_call_never_start_later() {
        let base = input();
        for blocked in [
            Input {
                calibration: None,
                ..base
            },
            Input { epoch: 0, ..base },
            Input {
                cancel: true,
                ..base
            },
            Input {
                call: Some((100_000, 1, 1, CallAdmissionEvent::OtherCall)),
                ..base
            },
        ] {
            let mut episode = Episode::default();
            assert!(episode.step(blocked, envelope()).is_none());
            assert!(
                episode
                    .step(Input { call: None, ..base }, envelope())
                    .is_none()
            );
        }
        let mut episode = Episode::default();
        assert!(
            episode
                .step(
                    base,
                    Envelope {
                        safe: false,
                        ..envelope()
                    }
                )
                .is_none()
        );
        assert!(episode.step(base, envelope()).is_none());
    }
    #[test]
    fn close_owner_epoch_change_and_deadline_hold_terminally() {
        for stop in [
            Input {
                cancel: true,
                call: None,
                ..input()
            },
            Input {
                epoch: 2,
                call: None,
                ..input()
            },
            Input {
                now_us: 600_000,
                call: None,
                ..input()
            },
        ] {
            let mut episode = Episode::default();
            assert!(episode.step(input(), envelope()).is_some());
            assert_eq!(episode.step(stop, envelope()), Some(envelope().hold));
            assert_eq!(
                episode.step(
                    Input {
                        call: None,
                        ..input()
                    },
                    envelope()
                ),
                Some(envelope().hold)
            );
            assert!(episode.holding());
        }
        let mut episode = Episode::default();
        assert!(episode.step(input(), envelope()).is_some());
        assert!(
            episode
                .step(
                    Input {
                        call: None,
                        ..input()
                    },
                    Envelope {
                        safe: false,
                        ..envelope()
                    }
                )
                .is_none()
        );
        assert_eq!(
            episode.step(
                Input {
                    call: None,
                    ..input()
                },
                envelope()
            ),
            Some(envelope().hold)
        );
    }
    #[test]
    fn releasing_an_owner_holds_its_latest_goal_not_the_experiments_old_one() {
        let mut episode = Episode::default();
        let _ = episode.step(input(), envelope());
        let no_call = Input {
            call: None,
            ..input()
        };
        let _ = episode.step(
            no_call,
            Envelope {
                safe: false,
                hold: [1030.0, 2030.0],
                ..envelope()
            },
        );
        let released = Envelope {
            hold: [1040.0, 2040.0],
            ..envelope()
        };
        assert_eq!(episode.step(no_call, released), Some(released.hold));
    }
    #[test]
    fn yaw_joins_pitch_once_and_no_face_can_restart_after_settle() {
        let mut episode = Episode::default();
        let base = Input {
            calibration: Some(Calibration {
                mapping: 900,
                ..input().calibration.unwrap()
            }),
            ..input()
        };
        assert_eq!(episode.step(base, envelope()), Some([1100.0, 2000.0]));
        let face = Input {
            call: None,
            now_us: 110_000,
            face: Some((110_000, 1, 1.0)),
            ..base
        };
        let moving = Envelope {
            settled: false,
            current: [1050.0, 2000.0],
            hold: [1050.0, 2000.0],
            high: [1200.0, 2100.0],
            ..envelope()
        };
        assert_eq!(episode.step(face, moving), Some([1100.0, 2100.0]));
        assert_eq!(
            episode.step(
                Input {
                    now_us: 120_000,
                    face: Some((120_000, 1, -1.0)),
                    ..face
                },
                moving
            ),
            Some([1100.0, 2100.0])
        );
        let settled = Envelope {
            settled: true,
            current: [1100.0, 2100.0],
            hold: [1100.0, 2100.0],
            ..moving
        };
        assert_eq!(
            episode.step(
                Input {
                    now_us: 130_000,
                    ..face
                },
                settled
            ),
            Some(settled.hold)
        );
        assert!(episode.holding());
        assert_eq!(
            episode.step(
                Input {
                    now_us: 140_000,
                    face: Some((140_000, 1, -1.0)),
                    ..face
                },
                settled
            ),
            Some(settled.hold)
        );
    }
    #[test]
    fn already_at_pitch_can_make_its_first_yaw_but_never_a_second() {
        let mut episode = Episode::default();
        let at_pitch = Envelope {
            current: [1100.0, 2000.0],
            hold: [1100.0, 2000.0],
            ..envelope()
        };
        assert_eq!(episode.step(input(), at_pitch), Some(at_pitch.hold));
        assert_eq!(
            episode.step(
                Input {
                    call: None,
                    now_us: 110_000,
                    face: Some((110_000, 1, 1.0)),
                    ..input()
                },
                at_pitch
            ),
            Some([1100.0, 2070.0])
        );
        let _ = episode.step(
            Input {
                call: None,
                now_us: 120_000,
                ..input()
            },
            Envelope {
                settled: false,
                ..at_pitch
            },
        );
        let settled = Envelope {
            current: [1100.0, 2070.0],
            hold: [1100.0, 2070.0],
            ..at_pitch
        };
        assert_eq!(
            episode.step(
                Input {
                    call: None,
                    now_us: 130_000,
                    ..input()
                },
                settled
            ),
            Some(settled.hold)
        );
        assert!(episode.holding());
    }
    #[test]
    fn real_bus_close_replay_and_privacy_expiry_cannot_restore_permission() {
        use lamp_msgs::ClockStamp;
        use std::sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        };
        let root = std::path::Path::new("/tmp").join(format!("ft-fences-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let clock = Arc::new(AtomicU64::new(100_000));
        let read = clock.clone();
        let bus = Bus::new(&root)
            .unwrap()
            .boot_id(Some("synthetic"))
            .clocks(|| 1000, move || read.load(Ordering::Relaxed));
        let mut inbox = Inbox::on(
            &bus,
            Some(Binding {
                unit: "synthetic".into(),
                measured_at: "synthetic".into(),
                calibration_id: "synthetic".into(),
                camera_binding: "synthetic".into(),
                device: "/synthetic".into(),
                standing_pose: [1000, 1000, 2000, 1000, 1000],
                pitch: 1100,
                pitch_bounds: [900, 1200],
                yaw_bounds: [1800, 2200],
                yaw_mapping: 100,
            }),
        )
        .unwrap();
        let mut voice = bus
            .publisher_declared(CallAdmission::TOPIC, &CallAdmission::declaration(), "voice")
            .unwrap();
        assert!(voice.stamp_monotonic_clock());
        let admission = |boot: &str, at, sequence| CallAdmission {
            stamp: ClockStamp {
                clock_id: "synthetic".into(),
                at_us: at,
                sequence,
            },
            session_id: boot.into(),
            request: sequence,
            event: CallAdmissionEvent::HeyLamp,
        };
        let mut episode = Episode::default();
        let mut privacy = bus
            .publisher_declared(
                MicrophonePrivacy::TOPIC,
                &MicrophonePrivacy::declaration(),
                "voice",
            )
            .unwrap();
        let mut eyes = bus
            .publisher_declared(FaceEvidence::TOPIC, &FaceEvidence::declaration(), "eyes")
            .unwrap();
        let mut epochs = bus
            .publisher_declared(FaceEpoch::TOPIC, &FaceEpoch::declaration(), "eyes")
            .unwrap();
        assert!(epochs.stamp_monotonic_clock());
        let mut closed = bus
            .publisher_declared(CameraClosed::TOPIC, &CameraClosed::declaration(), "eyes")
            .unwrap();
        assert!(privacy.stamp_monotonic_clock());
        assert!(eyes.stamp_monotonic_clock());
        let permit = |boot: &str, at, seq| MicrophonePrivacy {
            stamp: ClockStamp {
                clock_id: "synthetic".into(),
                at_us: at,
                sequence: seq,
            },
            session_id: boot.into(),
            controller_boot: "11111111111111111111111111111111".into(),
            microphone_generation: 1,
            observed_us: at,
            expires_at_us: at + 50_000,
            permitted: true,
            physical_muted: Some(false),
            no_slide: false,
        };
        let eyes_boot = eyes.boot().to_owned();
        let frame = |at, seq, epoch, opened| FaceEvidence {
            capture: ClockStamp {
                clock_id: "synthetic".into(),
                at_us: at,
                sequence: seq,
            },
            epoch_started_us: opened,
            ready_us: at,
            eyes_epoch: format!("{eyes_boot}/{epoch}"),
            face_count: 0,
            face: None,
        };
        let first = frame(100_000, 1, 1, 1);
        epochs
            .publish_json(
                1,
                &FaceEpoch {
                    camera_binding: "synthetic".into(),
                    stamp: ClockStamp {
                        clock_id: "synthetic".into(),
                        at_us: 1,
                        sequence: 1,
                    },
                    eyes_epoch: first.eyes_epoch.clone(),
                    open: true,
                    opened_us: None,
                },
            )
            .unwrap();
        privacy
            .publish_json(100_000, &permit(privacy.boot(), 100_000, 1))
            .unwrap();
        eyes.publish_json(100_000, &first).unwrap();
        voice
            .publish_json(100_000, &admission(voice.boot(), 100_000, 1))
            .unwrap();
        let opened = inbox.poll(100_000);
        assert_eq!(episode.step(opened, envelope()), Some([1100.0, 2000.0]));
        assert!(!opened.cancel);
        assert!(
            opened.at_writer(Duration::from_millis(50)).cancel,
            "permission must expire between poll and writer"
        );
        closed
            .publish_json(
                110_000,
                &CameraClosed {
                    close: 1,
                    released: true,
                },
            )
            .unwrap();
        clock.store(110_000, Ordering::Relaxed);
        let cut = inbox.poll(110_000);
        assert!(cut.cancel);
        assert_eq!(episode.step(cut, envelope()), Some(envelope().hold));
        voice
            .publish_json(111_000, &admission(voice.boot(), 111_000, 2))
            .unwrap();
        clock.store(111_000, Ordering::Relaxed);
        let later_call = inbox.poll(111_000);
        assert!(later_call.call.is_some());
        assert_eq!(
            episode.step(later_call, envelope()),
            Some(envelope().hold),
            "new call cannot move with camera still closed"
        );
        assert!(
            inbox.poll(111_000).cancel,
            "close must outlive the receiving tick"
        );
        let old = FaceEvidence {
            capture: ClockStamp {
                at_us: 120_000,
                sequence: 2,
                ..first.capture.clone()
            },
            ready_us: 120_000,
            ..first.clone()
        };
        clock.store(120_000, Ordering::Relaxed);
        eyes.publish_json(120_000, &old).unwrap();
        assert!(
            inbox.poll(120_000).cancel,
            "same camera epoch cannot reopen"
        );
        let reopened = FaceEvidence {
            capture: ClockStamp {
                at_us: 130_000,
                sequence: 3,
                ..first.capture.clone()
            },
            epoch_started_us: 125_000,
            ready_us: 130_000,
            eyes_epoch: format!("{}/2", eyes.boot()),
            ..first
        };
        clock.store(130_000, Ordering::Relaxed);
        epochs
            .publish_json(
                125_000,
                &FaceEpoch {
                    camera_binding: "synthetic".into(),
                    stamp: ClockStamp {
                        clock_id: "synthetic".into(),
                        at_us: 125_000,
                        sequence: 2,
                    },
                    eyes_epoch: reopened.eyes_epoch.clone(),
                    open: true,
                    opened_us: None,
                },
            )
            .unwrap();
        eyes.publish_json(130_000, &reopened).unwrap();
        assert!(
            inbox.poll(130_000).cancel,
            "new epoch cancels the old episode on transition"
        );
        assert!(!inbox.poll(130_001).cancel);
        // A fresh header wrapping a replayed older permission cannot reopen it.
        privacy
            .publish_json(131_000, &permit(privacy.boot(), 100_000, 1))
            .unwrap();
        clock.store(131_000, Ordering::Relaxed);
        assert!(inbox.poll(131_000).cancel);
        assert!(inbox.poll(131_001).cancel);
        privacy
            .publish_json(132_000, &permit(privacy.boot(), 132_000, 3))
            .unwrap();
        clock.store(132_000, Ordering::Relaxed);
        assert!(!inbox.poll(132_000).cancel);
        assert!(inbox.poll(182_000).cancel, "absence of renewal is closed");
        drop(privacy);
        let mut replacement = bus
            .publisher_declared(
                MicrophonePrivacy::TOPIC,
                &MicrophonePrivacy::declaration(),
                "voice",
            )
            .unwrap();
        assert!(replacement.stamp_monotonic_clock());
        clock.store(183_000, Ordering::Relaxed);
        replacement
            .publish_json(183_000, &permit(replacement.boot(), 183_000, 1))
            .unwrap();
        assert!(
            inbox.poll(183_000).cancel,
            "publisher replacement never revives permission"
        );
        drop(inbox);
        // A fresh reader sees generation 2 before a delayed older camera with a
        // newer bus sequence. The latter cannot renew the pitch permission.
        let mut epoch_only = Inbox::on(&bus, None).unwrap();
        let mut heartbeat = FaceEpoch {
            stamp: ClockStamp {
                clock_id: "synthetic".into(),
                at_us: 184_000,
                sequence: 3,
            },
            camera_binding: "synthetic".into(),
            eyes_epoch: format!("{eyes_boot}/2"),
            open: true,
            opened_us: Some(125_000),
        };
        epochs.publish_json(184_000, &heartbeat).unwrap();
        clock.store(184_000, Ordering::Relaxed);
        epoch_only.poll(184_000);
        assert!(!epoch_only.failed);
        assert_eq!(epoch_only.camera_opened_us, 125_000);
        heartbeat.stamp.at_us = 185_000;
        heartbeat.stamp.sequence += 1;
        heartbeat.eyes_epoch = format!("{eyes_boot}/1");
        heartbeat.opened_us = Some(1);
        epochs.publish_json(185_000, &heartbeat).unwrap();
        clock.store(185_000, Ordering::Relaxed);
        epoch_only.poll(185_000);
        assert!(
            epoch_only.failed,
            "old camera generation reopened from a heartbeat"
        );
        drop(epoch_only);
        drop(eyes);
        drop(closed);
        drop(replacement);
        drop(bus);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_late_face_cannot_become_a_new_yaw_and_first_write_rechecks_its_age() {
        let mut episode = Episode::default();
        let _ = episode.step(input(), envelope());
        let moving = Envelope {
            settled: false,
            current: [1050.0, 2000.0],
            hold: [1050.0, 2000.0],
            ..envelope()
        };
        let late = Input {
            call: None,
            now_us: 250_001,
            face: Some((110_000, 1, 1.0)),
            ..input()
        };
        assert_eq!(episode.step(late, moving), Some([1100.0, 2000.0]));
        let fresh = Input {
            call: None,
            now_us: 260_000,
            face: Some((260_000, 1, 1.0)),
            ..input()
        };
        assert_eq!(episode.step(fresh, moving), Some([1100.0, 2070.0]));
        assert!(
            episode.retire_if_expired(fresh.at_writer(Duration::from_micros(100_001)), moving.hold)
        );
        assert_eq!(
            episode.step(
                Input {
                    call: None,
                    now_us: 360_001,
                    ..input()
                },
                moving
            ),
            Some(moving.hold)
        );
    }
}
