//! Optional admission observations. Voice only tries a bounded queue; bus
//! filesystem work and subscriber delivery run on one separate worker.
use lamp_bus::Bus;
use lamp_msgs::{CallAdmission, CallAdmissionEvent, ClockStamp};
use std::{
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

pub const ENVIRONMENT: &str = "LAMP_FACE_TURN";
const CAPACITY: usize = 8;

#[derive(Clone, Copy)]
struct Pending {
    request: u64,
    event: CallAdmissionEvent,
    at_us: u64,
}

pub struct CallOut {
    sender: mpsc::SyncSender<Pending>,
    newest_request: u64,
    faulted: Arc<AtomicBool>,
}

impl CallOut {
    /// Startup only. A missing bus or identifiable host clock disables this
    /// observer, never the simple-call rule or voice readiness.
    pub fn on(root: &Path) -> io::Result<Self> {
        let root = root.to_owned();
        Self::start(move || Bus::new(&root), || {})
    }

    /// Also used by source/consumer tests with an injected bus clock.
    pub fn on_bus(bus: &Bus) -> io::Result<Self> {
        Self::on_bus_with(bus, || {})
    }

    fn on_bus_with(bus: &Bus, before_publish: impl FnMut() + Send + 'static) -> io::Result<Self> {
        let bus = bus.clone();
        Self::start(move || Ok(bus), before_publish)
    }

    fn start(
        make_bus: impl FnOnce() -> io::Result<Bus> + Send + 'static,
        mut before_publish: impl FnMut() + Send + 'static,
    ) -> io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Pending>(CAPACITY);
        let faulted = Arc::new(AtomicBool::new(false));
        let worker_faulted = faulted.clone();
        std::thread::Builder::new()
            .name("face-call-out".into())
            .spawn(move || {
                // Optional observation startup also stays off the voice thread.
                let setup = || -> io::Result<_> {
                    let bus = make_bus()?;
                    let clock = bus
                        .this_boot()
                        .ok_or_else(|| io::Error::other("call observer needs a host clock"))?
                        .to_owned();
                    let mut publisher = bus.publisher_declared(
                        CallAdmission::TOPIC,
                        &CallAdmission::declaration(),
                        "voice",
                    )?;
                    if !publisher.stamp_monotonic_clock() {
                        return Err(io::Error::other("call observer cannot stamp host clock"));
                    }
                    publisher.expires_after(Some(Duration::from_micros(CallAdmission::MAX_AGE_US)));
                    let session = publisher.boot().to_owned();
                    Ok((publisher, clock, session))
                };
                let (mut publisher, clock, session) = match setup() {
                    Ok(value) => value,
                    Err(error) => {
                        worker_faulted.store(true, Ordering::Release);
                        eprintln!("lamp-voice: face-turn observer unavailable: {error}");
                        return;
                    }
                };
                for pending in receiver {
                    // Discovery and filesystem work precede the guarded send.
                    if publisher.prepare_guarded_event().is_err() {
                        break;
                    }
                    before_publish();
                    let mut receipt = CallAdmission {
                        stamp: ClockStamp {
                            clock_id: clock.clone(),
                            at_us: pending.at_us,
                            sequence: publisher.totals().published.saturating_add(1),
                        },
                        session_id: session.clone(),
                        request: pending.request,
                        event: if worker_faulted.load(Ordering::Acquire) {
                            CallAdmissionEvent::Cancelled
                        } else {
                            pending.event
                        },
                    };
                    if receipt.check().is_err() {
                        break;
                    }
                    let Ok(bytes) = serde_json::to_vec(&receipt) else {
                        break;
                    };
                    let sent = publisher.publish_bytes_guarded(
                        pending.at_us,
                        lamp_bus::JSON,
                        &bytes,
                        || {
                            receipt.event == CallAdmissionEvent::Cancelled
                                || !worker_faulted.load(Ordering::Acquire)
                        },
                    );
                    if sent.is_ok()
                        && receipt.event == CallAdmissionEvent::Cancelled
                        && worker_faulted.load(Ordering::Acquire)
                    {
                        break;
                    }
                    if !sent.as_ref().is_ok_and(|sent| sent.dropped == 0)
                        || worker_faulted.load(Ordering::Acquire)
                    {
                        // A guarded fanout may have reached an earlier destination.
                        // Fence it even when revocation stopped the rest. Sequence
                        // follows accepted publications, including partial fanout.
                        receipt.event = CallAdmissionEvent::Cancelled;
                        receipt.stamp.sequence = publisher.totals().published.saturating_add(1);
                        let _ = publisher.publish_json(pending.at_us, &receipt);
                        break;
                    }
                }
            })?;
        Ok(Self {
            sender,
            newest_request: 0,
            faulted,
        })
    }

    /// Each opening request is observed once, including an other-call fence.
    /// A full queue drops the observation; it cannot delay an answer.
    pub fn admitted(&mut self, request: u64, named: bool, at_us: u64) {
        if self.faulted.load(Ordering::Acquire) || request <= self.newest_request {
            return;
        }
        self.newest_request = request;
        let event = if named {
            CallAdmissionEvent::HeyLamp
        } else {
            CallAdmissionEvent::OtherCall
        };
        self.offer(Pending {
            request,
            event,
            at_us,
        });
    }

    pub fn cancelled(&mut self, at_us: u64) {
        self.offer(Pending {
            request: self.newest_request,
            event: CallAdmissionEvent::Cancelled,
            at_us,
        });
    }
    fn offer(&self, pending: Pending) {
        if self.sender.try_send(pending).is_err() {
            // Fail closed permanently: the worker fences any queued calls
            // with cancellation before ending, rather than sending old work.
            self.faulted.store(true, Ordering::Release);
        }
    }
}

impl Drop for CallOut {
    fn drop(&mut self) {
        self.faulted.store(true, Ordering::Release);
        // Wake an idle publisher as well as retiring every queued admission.
        let _ = self.sender.try_send(Pending {
            request: self.newest_request,
            event: CallAdmissionEvent::Cancelled,
            at_us: lamp_ipc::monotonic_us(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_or_disconnected_observer_does_not_block_voice() {
        let (sender, receiver) = mpsc::sync_channel(CAPACITY);
        let mut out = CallOut {
            sender,
            newest_request: 0,
            faulted: Arc::new(AtomicBool::new(false)),
        };
        for request in 1..=100 {
            out.admitted(request, true, request);
        }
        assert_eq!(receiver.try_iter().count(), CAPACITY);
        drop(receiver);
        out.cancelled(200);
        out.admitted(101, true, 201);
        assert!(out.faulted.load(Ordering::Acquire));
        assert_eq!(out.newest_request, 9, "overflow fences later admissions");
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    #[test]
    fn overflow_and_shutdown_cancel_a_queued_admission_before_delivery() {
        for shutdown in [false, true] {
            let root = std::path::PathBuf::from(format!(
                "/tmp/s3q-{}-{}",
                std::process::id(),
                lamp_ipc::monotonic_us()
            ));
            let bus = Bus::new(&root).unwrap().boot_id(Some("test-host"));
            let mut input = bus
                .subscribe_typed(CallAdmission::TOPIC, "test", CallAdmission::TYPE)
                .unwrap();
            let (paused, waiting) = mpsc::sync_channel(1);
            let (resume, gate) = mpsc::sync_channel(1);
            let mut once = true;
            let mut out = CallOut::on_bus_with(&bus, move || {
                if once {
                    once = false;
                    paused.send(()).unwrap();
                    gate.recv_timeout(Duration::from_secs(2)).unwrap();
                }
            })
            .unwrap();
            out.admitted(1, true, lamp_ipc::monotonic_us());
            waiting.recv_timeout(Duration::from_secs(2)).unwrap();
            if !shutdown {
                for request in 2..=10 {
                    out.admitted(request, true, lamp_ipc::monotonic_us());
                }
            }
            let held = if shutdown {
                drop(out);
                None
            } else {
                Some(out)
            };
            resume.send(()).unwrap();
            let first = input
                .recv(Duration::from_secs(2))
                .unwrap()
                .expect("terminal fence");
            assert_eq!(
                first.parse::<CallAdmission>().unwrap().event,
                CallAdmissionEvent::Cancelled
            );
            assert!(
                input.recv(Duration::from_millis(20)).unwrap().is_none(),
                "no queued admission survives terminal fence"
            );
            drop(held);
            drop(input);
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
