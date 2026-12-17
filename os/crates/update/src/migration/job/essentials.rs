//! A held job has a stronger availability requirement than normal replay.
//! The ring reports even when the person has chosen to leave the light off.
use crate::world::Systemd;
use pai_bus::Bus;
use pai_msgs::Light;
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub(super) const UNITS: [&str; 3] = [
    "lamp-voice.service",
    "lamp-expression.service",
    "lamp-body.service",
];

fn workers(manager: &mut dyn Systemd) -> Result<[u32; 3], String> {
    let units = UNITS.map(String::from);
    let rows = manager.states(&units)?;
    let mut pids = [0; 3];
    for (i, name) in units.iter().enumerate() {
        let mut found = rows.iter().filter(|s| &s.unit == name);
        let s = found.next().ok_or("essential legacy service missing")?;
        if found.next().is_some() || s.active != "active" || s.sub != "running" || s.pid <= 1 {
            return Err(format!("essential service not running: {name}"));
        }
        pids[i] = s.pid;
    }
    Ok(pids)
}

#[derive(Debug)]
struct Sample {
    publisher: String,
    sequence: u64,
    at: u64,
}

fn sample(bus: &Bus) -> Option<Sample> {
    let msg = bus.latest(Light::TOPICS[1]).ok()??;
    if msg.expired
        || msg.header.source != "ring"
        || msg.header.type_name.as_deref() != Some(Light::TYPE)
        || msg.header.expires_ms != Some(3000)
    {
        return None;
    }
    msg.parse::<Light>().ok()?.check().ok()?;
    Some(Sample {
        publisher: msg.header.boot,
        sequence: msg.header.seq,
        at: msg.header.at_us,
    })
}

fn advancing(first: &Sample, next: &Sample) -> bool {
    first.publisher == next.publisher && first.sequence < next.sequence && first.at < next.at
}

pub(super) fn verify(root: &Path, manager: &mut dyn Systemd) -> Result<(), String> {
    let bus = Bus::new(root.join("run/lampos-bus")).map_err(|_| "legacy light bus unavailable")?;
    let until = Instant::now() + Duration::from_secs(20);
    let mut prior = None;
    loop {
        if let Some(next) = sample(&bus) {
            let live = workers(manager)?;
            if let Some((pids, first)) = &prior
                && *pids == live
                && advancing(first, &next)
            {
                return Ok(());
            }
            prior = Some((live, next));
        }
        if Instant::now() >= until {
            return Err("no advancing legacy ring evidence".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
pub(super) fn ring(root: &Path) -> std::sync::mpsc::Sender<()> {
    let bus = Bus::new(root.join("run/lampos-bus")).unwrap();
    let mut publisher = bus
        .publisher_declared(Light::TOPICS[1], &Light::declaration(), "ring")
        .unwrap();
    publisher.expires_after(Some(Duration::from_secs(3)));
    let off = Light::new(false, "warm", 1).unwrap();
    publisher.publish_json(1, &off).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut at = 100_001;
        while rx.recv_timeout(Duration::from_millis(100))
            == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        {
            if publisher.publish_json(at, &off).is_err() {
                break;
            }
            at += 100_000;
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_cached_frame_or_another_publisher_cannot_prove_progress() {
        let value = |publisher: &str, sequence, at| Sample {
            publisher: publisher.into(),
            sequence,
            at,
        };
        let first = value("a", 4, 42);
        assert!(!advancing(&first, &first));
        assert!(!advancing(&first, &value("b", 5, 43)));
        assert!(!advancing(&first, &value("a", 5, 42)));
        assert!(!advancing(&first, &value("a", 4, 43)));
        assert!(advancing(&first, &value("a", 5, 43)));
    }
}
