//! Numeric service events. Only the worker touches the bus. Dropping the
//! last sender lets it drain, then exit. Service shutdown never waits on it.
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{ServiceCall, ServiceResult};
use std::{
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
};

pub struct ServiceCalls {
    tx: SyncSender<ServiceCall>,
    dropped: Arc<AtomicU64>,
}

impl ServiceCalls {
    pub fn start(root: &Path, topic: &'static str, source: &'static str) -> io::Result<Self> {
        let bus = Bus::new(root)?;
        let (tx, rx) = sync_channel::<ServiceCall>(64);
        let dropped = Arc::new(AtomicU64::new(0));
        let pending = dropped.clone();
        crate::spawn_without_signals("service-calls", move || {
            let mut publisher = None;
            let mut failed = false;
            for event in rx {
                let lost = pending.swap(0, Ordering::Relaxed);
                if lost != 0 {
                    eprintln!("service events dropped on {topic}: {lost}");
                }
                let sent = publish(&bus, topic, source, &mut publisher, event);
                if sent.is_err() {
                    publisher = None;
                    if !failed {
                        eprintln!("service events unavailable on {topic}");
                    }
                }
                failed = sent.is_err();
            }
        })?;
        Ok(Self { tx, dropped })
    }

    /// False means no room or the worker is gone. Never wait for it.
    pub fn report(&self, started_us: u64, finished_us: u64, result: ServiceResult) -> bool {
        let queued = self
            .tx
            .try_send(ServiceCall {
                started_us,
                duration_us: finished_us.saturating_sub(started_us),
                result,
            })
            .is_ok();
        if !queued {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
        queued
    }
}

fn publish(
    bus: &Bus,
    topic: &str,
    source: &str,
    publisher: &mut Option<Publisher>,
    event: ServiceCall,
) -> io::Result<()> {
    let out = match publisher {
        Some(out) => out,
        None => {
            publisher.insert(bus.publisher_declared(topic, &ServiceCall::declaration(), source)?)
        }
    };
    out.publish_json(event.started_us.saturating_add(event.duration_us), &event)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stalled_or_gone_worker_cannot_hold_a_caller() {
        let (tx, rx) = sync_channel(1);
        let calls = ServiceCalls {
            tx,
            dropped: Arc::default(),
        };
        assert!(calls.report(7, 10, ServiceResult::Success));
        assert!(!calls.report(20, 30, ServiceResult::Refused));
        assert_eq!(calls.dropped.load(Ordering::Relaxed), 1);
        let first = rx.try_recv().unwrap();
        assert_eq!((first.started_us, first.duration_us), (7, 3));
        drop(rx);
        assert!(!calls.report(40, 50, ServiceResult::WriteFailed));
    }

    #[test]
    fn a_broken_bus_can_recover_on_the_next_call() {
        let root = Path::new("/tmp").join(format!(
            "svc-{}-{}",
            std::process::id(),
            crate::monotonic_us()
        ));
        std::fs::File::create_new(&root).unwrap();
        let bus = Bus::new(&root).unwrap();
        let mut publisher = None;
        let topic = ServiceCall::MEMORY_FORGET;
        let event = ServiceCall {
            started_us: crate::monotonic_us(),
            duration_us: 1,
            result: ServiceResult::WriteFailed,
        };
        assert!(publish(&bus, topic, "memory", &mut publisher, event).is_err());
        std::fs::remove_file(&root).unwrap();
        std::fs::create_dir(&root).unwrap();
        let mut sub = bus
            .subscribe_typed(topic, "test", ServiceCall::TYPE)
            .unwrap();
        publish(&bus, topic, "memory", &mut publisher, event).unwrap();
        let got = sub
            .recv(std::time::Duration::from_secs(2))
            .unwrap()
            .unwrap()
            .parse::<ServiceCall>()
            .unwrap();
        assert_eq!(got, event);
        drop(publisher);
        drop(sub);
        std::fs::remove_dir_all(root).unwrap();
    }
}
