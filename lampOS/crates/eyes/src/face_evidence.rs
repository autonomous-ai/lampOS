//! Optional capture evidence, before legacy face selection. No image or identity.
use crate::faces::Face;
use lamp_bus::{Bus, Publisher, Subscriber};
use lamp_camera::{DriverTimestamp, TimestampDomain, TimestampPoint};
use lamp_msgs::{
    CallAdmission, CallAdmissionEvent, CallStream, ClockStamp, FaceEpoch, FaceEvidence,
    FaceEvidenceFace,
};
use std::io;

pub const ENVIRONMENT: &str = "LAMP_FACE_TURN";

#[derive(Clone, Copy)]
pub struct Capture {
    pub timestamp: Option<DriverTimestamp>,
    pub sequence: u64,
    pub epoch: u64,
    pub hold: Option<u64>,
}

/// The currently open camera and its original privacy hold.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Open {
    pub at_us: u64,
    pub epoch: u64,
    pub hold: Option<u64>,
}

pub struct Producer {
    calls: Subscriber,
    voice: CallStream,
    requested_us: Option<u64>,
    out: Publisher,
    lifecycle: Publisher,
    lifecycle_sequence: u64,
    lease_at_us: Option<u64>,
    camera_binding: String,
    epoch: u64,
    opened: Option<Open>,
    failed: bool,
    clock_id: String,
}

impl Producer {
    pub fn from_environment() -> Option<Self> {
        if std::env::var(ENVIRONMENT).as_deref() != Ok("on")
            || std::env::var(crate::bus_out::ENVIRONMENT).as_deref() != Ok("on")
        {
            return None;
        }
        let clock = lamp_bus::kernel_boot_id();
        match Bus::from_environment().and_then(|bus| Self::on(&bus, true, clock)) {
            Ok(out) => out,
            Err(error) => {
                eprintln!("lamp-eyes: face evidence unavailable: {error}");
                None
            }
        }
    }

    /// Explicit switch and clock for replay, with the same real bus publisher.
    pub fn on(bus: &Bus, enabled: bool, clock_id: Option<&str>) -> io::Result<Option<Self>> {
        if !enabled {
            return Ok(None);
        }
        let Some(clock_id) = clock_id.filter(|id| {
            !id.is_empty()
                && id.len() <= 64
                && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }) else {
            return Ok(None);
        };
        if bus.this_boot() != Some(clock_id) {
            return Ok(None);
        }
        let mut out = bus.publisher_declared(
            FaceEvidence::TOPIC,
            &FaceEvidence::declaration(),
            FaceEvidence::SOURCE,
        )?;
        if !out.stamp_monotonic_clock() {
            return Ok(None);
        }
        let mut lifecycle = bus.publisher_declared(
            FaceEpoch::TOPIC,
            &FaceEpoch::declaration(),
            FaceEpoch::SOURCE,
        )?;
        if !lifecycle.stamp_monotonic_clock() {
            return Ok(None);
        }
        out.expires_after(Some(FaceEvidence::LASTS));
        let calls = bus.subscribe_typed(CallAdmission::TOPIC, "eyes", CallAdmission::TYPE)?;
        Ok(Some(Self {
            calls,
            voice: CallStream::default(),
            requested_us: None,
            out,
            lifecycle,
            lifecycle_sequence: 0,
            lease_at_us: None,
            camera_binding: String::new(),
            epoch: 0,
            opened: None,
            failed: false,
            clock_id: clock_id.to_owned(),
        }))
    }

    fn state(&mut self, at_us: u64, open: bool, opened_us: Option<u64>) -> io::Result<bool> {
        let state = FaceEpoch {
            stamp: ClockStamp {
                clock_id: self.clock_id.clone(),
                at_us,
                sequence: self.lifecycle_sequence + 1,
            },
            eyes_epoch: format!("{}/{}", self.out.boot(), self.epoch),
            camera_binding: self.camera_binding.clone(),
            open,
            opened_us,
        };
        if self.failed || state.check().is_err() {
            return Ok(false);
        }
        if let Err(error) = self.lifecycle.publish_json(at_us, &state) {
            self.failed = true;
            self.opened = None;
            return Err(error);
        }
        self.lifecycle_sequence += 1;
        Ok(true)
    }

    /// After successful driver open, under the permission from before open.
    /// Reusing a retired generation never opens it again.
    pub fn opened(
        &mut self,
        camera_binding: &str,
        open: Open,
        hold: Option<u64>,
    ) -> io::Result<bool> {
        if self.failed
            || open.epoch <= self.epoch
            || open.at_us == 0
            || hold.is_none()
            || open.hold != hold
        {
            return Ok(false);
        }
        self.camera_binding.clear();
        self.camera_binding.push_str(camera_binding);
        self.epoch = open.epoch;
        self.opened = None;
        if !self.state(open.at_us, true, None)? {
            return Ok(false);
        }
        self.opened = Some(open);
        self.lease_at_us = None;
        Ok(true)
    }

    /// Invalidate before the driver is stopped, including automatic reopen.
    /// Failure retires this producer: it can never emit fresh evidence again.
    pub fn close(&mut self, now_us: u64) -> io::Result<bool> {
        self.requested_us = None;
        if self.opened.take().is_none() {
            return Ok(false);
        }
        self.state(now_us, false, None)
    }

    /// Also catches a privacy close and renewal coalesced while the loop was busy.
    pub fn permission(&mut self, hold: Option<u64>, now_us: u64) -> io::Result<bool> {
        if self.opened.is_some_and(|open| open.hold != hold) {
            self.close(now_us)
        } else {
            Ok(false)
        }
    }

    /// Keep a live-camera lease through the 600 ms search cadence. Only
    /// actual, permission-bound SOE frames renew it, at most twice per lease.
    pub fn captured(&mut self, frame: Capture, hold: Option<u64>, now_us: u64) -> io::Result<bool> {
        let Some(open) = self.opened.filter(|open| {
            hold.is_some() && open.hold == hold && frame.hold == hold && frame.epoch == open.epoch
        }) else {
            return Ok(false);
        };
        let Some(time) = frame.timestamp.filter(|t| {
            t.domain == TimestampDomain::HostMonotonic
                && t.point == TimestampPoint::StartOfExposure
                && t.micros >= open.at_us
                && t.micros <= now_us
                && now_us - t.micros <= 100_000
        }) else {
            return Ok(false);
        };
        if self
            .lease_at_us
            .is_some_and(|prior| time.micros.saturating_sub(prior) < CallAdmission::MAX_AGE_US / 2)
        {
            return Ok(false);
        }
        self.lease_at_us = Some(time.micros);
        self.state(time.micros, true, Some(open.at_us))
    }

    /// A spoken opening brings one detector look forward to its first usable
    /// exposure. A cancellation in the same drain wins before any inference.
    pub fn take_call_look(
        &mut self,
        capture: Option<Capture>,
        hold: Option<u64>,
        now_us: u64,
    ) -> bool {
        let Some(open) = self
            .opened
            .filter(|open| !self.failed && hold.is_some() && open.hold == hold)
        else {
            self.requested_us = None;
            return false;
        };
        for _ in 0..8 {
            match self.calls.recv(std::time::Duration::ZERO) {
                Ok(None) => break,
                Ok(Some(message)) => match self.voice.take(&message, &self.clock_id, now_us) {
                    Ok(Some(call)) => {
                        self.requested_us = (call.event == CallAdmissionEvent::HeyLamp
                            && call.stamp.at_us >= open.at_us)
                            .then_some(call.stamp.at_us);
                    }
                    Ok(None) => {}
                    Err(_) => {
                        self.requested_us = None;
                    }
                },
                Err(_) => {
                    self.requested_us = None;
                    return false;
                }
            }
        }
        // A ninth receipt could revoke the pending one. Drop the batch.
        if !matches!(self.calls.recv(std::time::Duration::ZERO), Ok(None)) {
            self.requested_us = None;
            return false;
        }
        let Some(at) = self.requested_us else {
            return false;
        };
        if now_us.saturating_sub(at) >= CallAdmission::MAX_AGE_US {
            self.requested_us = None;
            return false;
        }
        let fresh = capture.is_some_and(|frame| {
            frame.epoch == open.epoch
                && frame.hold == hold
                && frame.timestamp.is_some_and(|t| {
                    t.domain == TimestampDomain::HostMonotonic
                        && t.point == TimestampPoint::StartOfExposure
                        && t.micros > at
                        && t.micros <= now_us
                        && now_us - t.micros <= 100_000
                })
        });
        if fresh {
            self.requested_us = None;
        }
        fresh
    }

    /// Called only for an actual detector result, including an empty result.
    /// A skipped detector is not fresh evidence that the room is empty.
    pub fn saw(
        &mut self,
        capture: Capture,
        open: Open,
        hold: Option<u64>,
        faces: &[Face],
        filled: (usize, usize),
        now_us: u64,
    ) -> io::Result<bool> {
        self.permission(hold, now_us)?;
        if self.failed || self.opened != Some(open) {
            return Ok(false);
        }
        let Some(timestamp) = capture.timestamp.filter(|at| {
            at.domain == TimestampDomain::HostMonotonic
                && at.point == TimestampPoint::StartOfExposure
        }) else {
            return Ok(false);
        };
        if hold.is_none()
            || hold != capture.hold
            || hold != open.hold
            || capture.epoch != open.epoch
            || filled.0 == 0
            || filled.1 == 0
            || faces.iter().any(|face| {
                ![face.x, face.y, face.width, face.height, face.score]
                    .into_iter()
                    .all(f32::is_finite)
                    || face.width <= 0.0
                    || face.height <= 0.0
                    || !(crate::faces::LEAST_SCORE..=1.0).contains(&face.score)
            })
        {
            return Ok(false);
        }
        let face = match faces {
            [face]
                if face.height / filled.1 as f32 >= crate::sight::LEAST_SIZE
                    && face.x >= 0.0
                    && face.y >= 0.0
                    && face.x + face.width <= filled.0 as f32
                    && face.y + face.height <= filled.1 as f32 =>
            {
                let [left, top, right, bottom] = crate::bus_out::edges(face, filled);
                if left >= right || top >= bottom {
                    return Ok(false);
                }
                Some(FaceEvidenceFace {
                    x: (left + right) / 2.0,
                    y: (top + bottom) / 2.0,
                })
            }
            _ => None,
        };
        let evidence = FaceEvidence {
            capture: ClockStamp {
                clock_id: self.clock_id.clone(),
                at_us: timestamp.micros,
                sequence: capture.sequence,
            },
            epoch_started_us: open.at_us,
            ready_us: now_us,
            eyes_epoch: format!("{}/{}", self.out.boot(), open.epoch),
            face_count: match faces.len().try_into() {
                Ok(count) => count,
                Err(_) => return Ok(false),
            },
            face,
        };
        if !evidence.current_at(
            FaceEvidence::SOURCE,
            self.out.boot(),
            &self.clock_id,
            now_us,
        ) {
            return Ok(false);
        }
        self.out.publish_json(now_us, &evidence)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_camera::{TimestampDomain, TimestampPoint};
    use std::{
        sync::atomic::{AtomicU64, Ordering},
        time::Duration,
    };

    fn fixture() -> (std::path::PathBuf, Bus) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::path::PathBuf::from("/tmp").join(format!(
            "fe-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let bus = Bus::new(&root)
            .unwrap()
            .boot_id(Some("test-boot"))
            .clocks(|| 1_000, || 3_000);
        (root, bus)
    }
    fn capture() -> Capture {
        Capture {
            timestamp: Some(DriverTimestamp {
                micros: 2_000,
                domain: TimestampDomain::HostMonotonic,
                point: TimestampPoint::StartOfExposure,
            }),
            sequence: 1,
            epoch: 1,
            hold: Some(4),
        }
    }
    fn face() -> Face {
        Face {
            score: 0.9,
            x: 20.0,
            y: 10.0,
            width: 20.0,
            height: 20.0,
            marks: [(0.0, 0.0); 5],
        }
    }

    #[test]
    fn face_turn_first_fresh_exposure_is_looked_at_once_and_a_stop_retires_the_request() {
        let (root, bus) = fixture();
        let mut eyes = Producer::on(&bus, true, Some("test-boot"))
            .unwrap()
            .unwrap();
        let open = Open {
            at_us: 1_000,
            epoch: 1,
            hold: Some(4),
        };
        assert!(eyes.opened("synthetic", open, Some(4)).unwrap());
        let mut voice = bus
            .publisher_declared(CallAdmission::TOPIC, &CallAdmission::declaration(), "voice")
            .unwrap();
        assert!(voice.stamp_monotonic_clock());
        let mut sequence = 0;
        let mut publish = |event, request, at| {
            sequence += 1;
            voice
                .publish_json(
                    at,
                    &CallAdmission {
                        stamp: ClockStamp {
                            clock_id: "test-boot".into(),
                            at_us: at,
                            sequence,
                        },
                        session_id: voice.boot().into(),
                        request,
                        event,
                    },
                )
                .unwrap();
        };
        let frame = |at| {
            Some(Capture {
                timestamp: Some(DriverTimestamp {
                    micros: at,
                    domain: TimestampDomain::HostMonotonic,
                    point: TimestampPoint::StartOfExposure,
                }),
                ..capture()
            })
        };
        publish(CallAdmissionEvent::HeyLamp, 1, 2_100);
        assert!(!eyes.take_call_look(frame(2_100), Some(4), 3_000));
        assert!(eyes.take_call_look(frame(2_200), Some(4), 3_000));
        publish(CallAdmissionEvent::HeyLamp, 1, 2_300);
        assert!(!eyes.take_call_look(frame(2_400), Some(4), 3_000));
        publish(CallAdmissionEvent::HeyLamp, 2, 2_500);
        publish(CallAdmissionEvent::Cancelled, 2, 2_510);
        assert!(!eyes.take_call_look(frame(2_600), Some(4), 3_000));
        publish(CallAdmissionEvent::OtherCall, 3, 2_650);
        assert!(!eyes.take_call_look(frame(2_700), Some(4), 3_000));
        publish(CallAdmissionEvent::HeyLamp, 4, 2_800);
        assert!(!eyes.take_call_look(frame(2_900), Some(5), 3_000));
        eyes.permission(Some(5), 3_000).unwrap();
        assert!(!eyes.take_call_look(frame(2_900), Some(5), 3_000));
        drop(eyes);
        drop(voice);
        drop(bus);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn face_turn_camera_lease_uses_exposures_between_detector_looks() {
        let (root, bus) = fixture();
        let mut eyes = Producer::on(&bus, true, Some("test-boot"))
            .unwrap()
            .unwrap();
        let open = Open {
            at_us: 1_000,
            epoch: 1,
            hold: Some(4),
        };
        assert!(eyes.opened("synthetic", open, Some(4)).unwrap());
        assert!(eyes.captured(capture(), Some(4), 3_000).unwrap());
        assert!(!eyes.captured(capture(), Some(4), 4_000).unwrap());
        assert!(!eyes.captured(capture(), None, 4_000).unwrap());
        let mut renewal = capture();
        renewal.timestamp.as_mut().unwrap().micros += 250_000;
        assert!(eyes.captured(renewal, Some(4), 253_000).unwrap());
        assert!(!eyes.captured(renewal, Some(4), 700_000).unwrap());
        assert!(eyes.close(700_001).unwrap());
        assert!(!eyes.captured(renewal, Some(4), 700_002).unwrap());
        drop(eyes);
        drop(bus);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn actual_producer_preserves_capture_and_ambiguity_over_the_bus() {
        let (root, bus) = fixture();
        let mut out = Producer::on(&bus, true, Some("test-boot"))
            .unwrap()
            .unwrap();
        assert!(
            out.opened(
                "synthetic",
                Open {
                    at_us: 1_000,
                    epoch: 1,
                    hold: Some(4)
                },
                Some(4)
            )
            .unwrap()
        );
        let mut reader = bus
            .subscribe_typed(FaceEvidence::TOPIC, "test", FaceEvidence::TYPE)
            .unwrap();
        for faces in [vec![face()], vec![face(), face()], vec![]] {
            assert!(
                out.saw(
                    capture(),
                    Open {
                        at_us: 1_000,
                        epoch: 1,
                        hold: Some(4)
                    },
                    Some(4),
                    &faces,
                    (100, 100),
                    3_000
                )
                .unwrap()
            );
            let wire = reader.recv(Duration::from_secs(1)).unwrap().unwrap();
            assert_eq!(wire.header.clock.as_deref(), Some("test-boot"));
            let evidence: FaceEvidence = wire.parse().unwrap();
            assert_eq!(evidence.capture.at_us, 2_000);
            assert_eq!(evidence.epoch_started_us, 1_000);
            assert_eq!(evidence.ready_us, 3_000);
            assert_eq!(evidence.face_count, faces.len() as u32);
            assert_eq!(evidence.face.is_some(), faces.len() == 1);
            if let Some(face) = &evidence.face {
                assert_eq!((face.x, face.y), (0.3, 0.2));
            }
            assert!(evidence.current_at(FaceEvidence::SOURCE, out.out.boot(), "test-boot", 3_000));
            assert!(!evidence.current_at("other", out.out.boot(), "test-boot", 3_000));
            assert!(!evidence.current_at(FaceEvidence::SOURCE, "retired", "test-boot", 3_000));
            assert!(!evidence.current_at(
                FaceEvidence::SOURCE,
                out.out.boot(),
                "other-boot",
                3_000
            ));
            assert!(!evidence.current_at(
                FaceEvidence::SOURCE,
                out.out.boot(),
                "test-boot",
                503_000
            ));
        }
        assert!(
            out.saw(
                capture(),
                Open {
                    at_us: 1_000,
                    epoch: 1,
                    hold: Some(4)
                },
                Some(4),
                &[Face {
                    height: 5.0,
                    ..face()
                }],
                (100, 100),
                3_000
            )
            .unwrap()
        );
        let distant: FaceEvidence = reader
            .recv(Duration::from_secs(1))
            .unwrap()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(distant.face_count, 1);
        assert!(distant.face.is_none());
        drop(reader);
        drop(out);
        drop(bus);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn closed_changed_epoch_unknown_or_stale_capture_publishes_nothing() {
        let (root, bus) = fixture();
        let mut out = Producer::on(&bus, true, Some("test-boot"))
            .unwrap()
            .unwrap();
        assert!(
            out.opened(
                "synthetic",
                Open {
                    at_us: 1_000,
                    epoch: 1,
                    hold: Some(4)
                },
                Some(4)
            )
            .unwrap()
        );
        let mut reader = bus
            .subscribe_typed(FaceEvidence::TOPIC, "test", FaceEvidence::TYPE)
            .unwrap();
        for (index, (mut read, ready, mut epoch, hold, now)) in [
            (capture(), 1_000, 1, None, 3_000),
            (capture(), 1_000, 1, Some(5), 3_000),
            (capture(), 1_000, 2, Some(4), 3_000),
            (
                Capture {
                    timestamp: None,
                    ..capture()
                },
                1_000,
                1,
                Some(4),
                3_000,
            ),
            (
                Capture {
                    timestamp: Some(DriverTimestamp {
                        domain: TimestampDomain::Unknown,
                        ..capture().timestamp.unwrap()
                    }),
                    ..capture()
                },
                1_000,
                1,
                Some(4),
                3_000,
            ),
            (
                Capture {
                    timestamp: Some(DriverTimestamp {
                        point: TimestampPoint::EndOfFrame,
                        ..capture().timestamp.unwrap()
                    }),
                    ..capture()
                },
                1_000,
                1,
                Some(4),
                3_000,
            ),
            (capture(), 2_001, 1, Some(4), 3_000),
            (capture(), 1_000, 1, Some(4), 1_999),
            (capture(), 1_000, 1, Some(4), 503_000),
        ]
        .into_iter()
        .enumerate()
        {
            // Every negative gets a fresh live stream, not an already-closed one.
            let generation = index as u64 + 2;
            let _ = out.close(1_000);
            assert!(
                out.opened(
                    "synthetic",
                    Open {
                        at_us: 1_000,
                        epoch: generation,
                        hold: Some(4)
                    },
                    Some(4)
                )
                .unwrap()
            );
            read.epoch += generation - 1;
            epoch += generation - 1;
            assert!(
                !out.saw(
                    read,
                    Open {
                        at_us: ready,
                        epoch,
                        hold: Some(4)
                    },
                    hold,
                    &[face()],
                    (100, 100),
                    now
                )
                .unwrap()
            );
        }
        let _ = out.close(1_000);
        assert!(
            out.opened(
                "synthetic",
                Open {
                    at_us: 1_000,
                    epoch: 99,
                    hold: Some(4)
                },
                Some(4)
            )
            .unwrap()
        );
        for bad in [
            Face {
                x: f32::NAN,
                ..face()
            },
            Face {
                score: f32::INFINITY,
                ..face()
            },
            Face {
                score: 0.1,
                ..face()
            },
            Face {
                width: -1.0,
                ..face()
            },
        ] {
            assert!(
                !out.saw(
                    Capture {
                        epoch: 99,
                        ..capture()
                    },
                    Open {
                        at_us: 1_000,
                        epoch: 99,
                        hold: Some(4)
                    },
                    Some(4),
                    &[bad],
                    (100, 100),
                    3_000
                )
                .unwrap()
            );
        }
        // A close/reopen coalesced while the main loop was busy changes
        // permission even if the device was not reopened yet.
        assert!(
            !out.saw(
                Capture {
                    hold: Some(5),
                    epoch: 99,
                    ..capture()
                },
                Open {
                    at_us: 1_000,
                    epoch: 99,
                    hold: Some(4)
                },
                Some(5),
                &[face()],
                (100, 100),
                3_000
            )
            .unwrap()
        );
        assert!(reader.recv(Duration::ZERO).unwrap().is_none());
        drop(reader);
        drop(out);
        drop(bus);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn off_or_no_boot_clock_creates_no_topic() {
        let (root, bus) = fixture();
        for (on, clock) in [(false, Some("test-boot")), (true, None), (true, Some(""))] {
            assert!(Producer::on(&bus, on, clock).unwrap().is_none());
        }
        assert!(!root.join(FaceEvidence::TOPIC).exists());
        assert!(!root.join(FaceEpoch::TOPIC).exists());
        drop(bus);
        if root.exists() {
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
