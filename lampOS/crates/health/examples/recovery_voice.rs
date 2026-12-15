//! Read-only, numeric voice-input evidence for an evaluation recovery drill.
//! This example is not installed with the product. See docs/health.md.

use lamp_bus::{Bus, Kind, Message};
use lamp_msgs::VoiceTiming;
use std::{collections::BTreeMap, process::ExitCode, time::Duration};

const MAX_AGE_US: u64 = 500_000;
const MAX_SPAN_US: u64 = 2_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Refusal {
    Read = 1,
    Unit = 2,
    Message = 3,
    Session = 4,
    Clock = 5,
    Input = 6,
    Progress = 7,
    Platform = 8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Unit {
    pid: u32,
    invocation: String,
}

fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn unit(text: &str) -> Result<Unit, Refusal> {
    let mut fields = BTreeMap::new();
    for line in text.lines() {
        let (key, value) = line.split_once('=').ok_or(Refusal::Read)?;
        if fields.insert(key, value).is_some() {
            return Err(Refusal::Read);
        }
    }
    if fields.len() != 4 {
        return Err(Refusal::Read);
    }
    if fields.get("ActiveState") != Some(&"active") || fields.get("SubState") != Some(&"running") {
        return Err(Refusal::Unit);
    }
    let pid = fields
        .get("MainPID")
        .and_then(|v| v.parse().ok())
        .filter(|p| *p > 0)
        .ok_or(Refusal::Unit)?;
    let invocation = fields
        .get("InvocationID")
        .filter(|v| hex(v, 32))
        .ok_or(Refusal::Unit)?
        .to_string();
    Ok(Unit { pid, invocation })
}

fn session_matches(session: &str, invocation: &str) -> bool {
    session == invocation
        || session
            .strip_prefix(invocation)
            .and_then(|tail| tail.strip_prefix('-'))
            .filter(|n| !n.starts_with('0') && n.bytes().all(|c| c.is_ascii_digit()))
            .and_then(|n| n.parse::<u64>().ok())
            .is_some_and(|n| n > 0)
}

struct Observation {
    before: Unit,
    after: Unit,
    boot: String,
    started_us: u64,
    checked_us: u64,
    message: Message,
}

struct Point {
    unit: Unit,
    publisher: String,
    sequence: u64,
    timing: VoiceTiming,
    started_us: u64,
    checked_us: u64,
}

fn point(observation: Observation) -> Result<Point, Refusal> {
    let Observation {
        before,
        after,
        boot,
        started_us,
        checked_us,
        message,
    } = observation;
    if before != after {
        return Err(Refusal::Unit);
    }
    let header = &message.header;
    if header.topic != VoiceTiming::TOPIC
        || header.kind != Kind::Latest
        || header.type_name.as_deref() != Some(VoiceTiming::TYPE)
        || header.source != "voice"
        || !hex(&header.boot, 16)
        || header.seq == 0
        || header.expires_ms != Some(500)
    {
        return Err(Refusal::Message);
    }
    let timing: VoiceTiming = message.parse().map_err(|_| Refusal::Message)?;
    timing.check().map_err(|_| Refusal::Message)?;
    if !session_matches(&timing.session_id, &before.invocation) {
        return Err(Refusal::Session);
    }
    // VoiceTiming explicitly uses this boot's CLOCK_MONOTONIC. Older voice
    // publishers omit the optional header clock; do not replace the typed
    // timestamp with the transport's wall-clock expiry decision.
    if boot.is_empty()
        || timing.stamp.clock_id != boot
        || header.clock.as_ref().is_some_and(|clock| clock != &boot)
        || checked_us < started_us
        || checked_us - started_us > MAX_SPAN_US
        || timing.stamp.at_us > header.at_us
        || header.at_us > checked_us
        || checked_us.saturating_sub(timing.stamp.at_us) >= MAX_AGE_US
        || timing.stamp.sequence == 0
    {
        return Err(Refusal::Clock);
    }
    if !timing.accepting_input {
        return Err(Refusal::Input);
    }
    Ok(Point {
        unit: before,
        publisher: header.boot.clone(),
        sequence: header.seq,
        timing,
        started_us,
        checked_us,
    })
}

fn pair(first: Point, second: Point) -> Result<(u64, u64), Refusal> {
    if first.unit != second.unit
        || first.publisher != second.publisher
        || first.timing.session_id != second.timing.session_id
        || first.timing.stamp.clock_id != second.timing.stamp.clock_id
        || second.sequence <= first.sequence
        || second.timing.stamp.sequence <= first.timing.stamp.sequence
        || second.timing.stamp.at_us <= first.timing.stamp.at_us
        || second.timing.stamp.at_us <= first.checked_us
    {
        return Err(Refusal::Progress);
    }
    if second.started_us < first.checked_us
        || second.checked_us < first.started_us
        || second.checked_us - first.started_us > MAX_SPAN_US
    {
        return Err(Refusal::Clock);
    }
    Ok((
        second.checked_us - second.timing.stamp.at_us,
        second.checked_us - first.started_us,
    ))
}

fn current_unit() -> Result<Unit, Refusal> {
    // Fixed paths and four bounded systemd properties; no shell or unit text.
    // The caller also wraps the entire example in the documented outer timeout.
    let output = std::process::Command::new("/usr/bin/timeout")
        .args([
            "--signal=KILL",
            "1s",
            "/usr/bin/systemctl",
            "show",
            "lamp-voice.service",
            "--property=ActiveState,SubState,MainPID,InvocationID",
        ])
        .env_clear()
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .map_err(|_| Refusal::Read)?;
    if !output.status.success() || output.stdout.len() > 512 {
        return Err(Refusal::Read);
    }
    unit(std::str::from_utf8(&output.stdout).map_err(|_| Refusal::Read)?)
}

fn observe(
    bus: &Bus,
    mut read_unit: impl FnMut() -> Result<Unit, Refusal>,
) -> Result<Point, Refusal> {
    let started_us = bus.now().monotonic_us;
    let before = read_unit()?;
    let message = bus
        .latest(VoiceTiming::TOPIC)
        .map_err(|_| Refusal::Read)?
        .ok_or(Refusal::Read)?;
    let after = read_unit()?;
    let checked_us = bus.now().monotonic_us;
    point(Observation {
        before,
        after,
        message,
        started_us,
        checked_us,
        boot: bus.this_boot().ok_or(Refusal::Clock)?.to_owned(),
    })
}

fn run() -> Result<(u64, u64), Refusal> {
    if !cfg!(target_os = "linux") || std::env::args_os().len() != 1 {
        return Err(Refusal::Platform);
    }
    // No publisher enumeration (which prunes leases), subscription or writes.
    // Do not take an ambient LAMP_BUS_ROOT override as the product bus.
    let bus = Bus::new("/run/lampos-bus").map_err(|_| Refusal::Read)?;
    let first = observe(&bus, current_unit)?;
    std::thread::sleep(Duration::from_millis(150));
    pair(first, observe(&bus, current_unit)?)
}

fn main() -> ExitCode {
    match run() {
        Ok((age, span)) => {
            println!(
                "{{\"version\":1,\"ready\":1,\"code\":0,\"age_us\":{age},\"span_us\":{span}}}"
            );
            ExitCode::SUCCESS
        }
        Err(code) => {
            println!("{{\"version\":1,\"ready\":0,\"code\":{}}}", code as u8);
            ExitCode::from(3)
        }
    }
}

#[cfg(test)]
#[path = "recovery_voice/tests.rs"]
mod tests;
