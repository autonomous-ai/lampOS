//! Finite counts-only measurement, in its own process. The existing Voice
//! controller must grant capture throughout. The normal microphone boundary
//! enforces its own leases, read deadlines and reopen rules too.
use lamp_audio::capture::{CaptureConfig, Microphone};
use lamp_bus::Bus;
use lamp_ipc::monotonic_us;
use lamp_msgs::MicrophonePrivacy;
use lamp_turn_owner::{Controller, MonoTime, Permission};
use std::{
    io,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn lease(bus: &Bus, clock: &str) -> super::Result<MicrophonePrivacy> {
    let message = bus
        .latest(MicrophonePrivacy::TOPIC)?
        .ok_or_else(|| io::Error::other("no live microphone permit"))?;
    let unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_millis()
        .try_into()?;
    let lease = MicrophonePrivacy::from_message(&message, clock, monotonic_us(), unix_ms)?;
    if !lease.permitted {
        return Err(io::Error::other("microphone closed").into());
    }
    Ok(lease)
}

fn cpu_ns() -> u64 {
    let ts = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

pub(super) fn run(blocks: usize) -> super::Result<()> {
    if !(200..=6000).contains(&blocks) {
        return Err(io::Error::other("expected 200..6000 blocks").into());
    }
    let bus = Bus::from_environment()?;
    let clock = lamp_controls::runtime::clock_id(None)?;
    let mut last = lease(&bus, &clock)?;
    let boot = lamp_voice::process::parse_boot(&last.controller_boot)?;
    let now = || MonoTime::from_micros(monotonic_us());
    let mut controller = Controller::new(boot, now());
    let mut mic = Microphone::new("plug:device_micro2", boot, CaptureConfig::default())?;
    controller.set_microphone_permission(now(), Permission::Allowed)?;
    mic.install(controller.snapshot(now())?)?;
    mic.prepare()?;
    let mut check = || -> super::Result<()> {
        let next = lease(&bus, &clock)?;
        if next.controller_boot != last.controller_boot
            || next.session_id != last.session_id
            || next.microphone_generation != last.microphone_generation
            || next.stamp.sequence < last.stamp.sequence
            || next.stamp.sequence > last.stamp.sequence.saturating_add(1)
            || next.observed_us < last.observed_us
            || next.stamp.at_us > last.expires_at_us
        {
            return Err(io::Error::other("discontinuous microphone permit").into());
        }
        last = next;
        Ok(())
    };
    check()?;
    mic.start_prepared()?;
    let deadline = Instant::now() + Duration::from_millis(blocks as u64 * 20 + 3000);
    let (mut seen, mut stamped, mut cpu, mut calls) = (0, 0, 0, 0);
    while seen < blocks {
        if Instant::now() >= deadline {
            return Err(io::Error::other("capture deadline").into());
        }
        check()?;
        mic.install(controller.snapshot(now())?)?;
        // Count the same complete capture path in each arm. Exclude permit
        // file IO and idle sleep. Account for nonblocking partial/empty reads.
        let before = cpu_ns();
        let frame = mic.try_read()?;
        cpu += cpu_ns() - before;
        calls += 1;
        if let Some(frame) = frame {
            check()?;
            seen += 1;
            stamped += usize::from(frame.timing.capture_span_us.is_some());
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    drop(mic);
    println!(r#"{{"blocks":{seen},"capture_calls":{calls},"stamped":{stamped},"cpu_ns":{cpu}}}"#);
    Ok(())
}
