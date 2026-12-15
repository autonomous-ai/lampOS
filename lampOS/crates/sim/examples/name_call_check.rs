//! `cargo run --release -p lamp-sim --example name_call_check -- BUS_ROOT [TIMES]`: a fresh `name/heard` on a running virtual lamp's bus, and what answers it. For a lamp started
//! with `LAMP_SOUNDS=on lamp-sim run DIR --microphone`: the real lamp-body (`--look-at-name on`) plays
//! its called clip on `body/gesture`. The real lamp-name cannot be made to hear its name without speech, and no speech is made or kept here, so the hearing is the
//! message lamp-name itself would say (score 0.97, as a call scores), sent by this program under its own name. Each line gives the call's time on this machine's monotonic clock, so the gaps between calls can be read. Nothing is written or recorded.
use lamp_bus::Bus;
use lamp_msgs::{BodyGesture, GestureState, NameHeard};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().expect("BUS_ROOT"));
    let times: usize = args.next().map_or(3, |n| n.parse().expect("TIMES"));
    let bus = Bus::new(&root)?;
    let mut gesture =
        bus.subscribe_typed(BodyGesture::TOPIC, "name_call_check", BodyGesture::TYPE)?;
    let mut call = bus.publisher_declared(
        NameHeard::TOPIC,
        &NameHeard::declaration(),
        "name_call_check",
    )?;
    for n in 1..=times {
        // The body lets a call this soon after the last one go (CALLED_EVERY, 10 s).
        std::thread::sleep(Duration::from_secs(if n == 1 { 2 } else { 11 }));
        // What was said before this call is not its answer: an earlier clip's `over` waits in the queue.
        while gesture.recv(Duration::ZERO)?.is_some() {}
        let sent = Instant::now();
        let at_us = lamp_ipc::monotonic_us();
        call.publish_json(
            at_us,
            &NameHeard {
                score: 0.97,
                ago_ms: 300,
            },
        )?;
        let mut began = None;
        while sent.elapsed() < Duration::from_secs(12) && began.is_none() {
            if let Some(message) = gesture.recv(Duration::from_millis(10))?
                && let Ok(told) = message.parse::<BodyGesture>()
                && told.name == "called"
                && told.state == GestureState::Began
            {
                began = Some(sent.elapsed());
            }
        }
        println!(
            "call {n} at {:.2} s: body/gesture called {}",
            at_us as f64 / 1e6,
            began.map_or("none within 12 s".to_owned(), |at| format!(
                "began after {:.2} s",
                at.as_secs_f64()
            )),
        );
    }
    Ok(())
}
