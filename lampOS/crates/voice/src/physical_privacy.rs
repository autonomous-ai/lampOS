//! Dedicated GPIO process for the installed active-low privacy switch.
//! Linux ownership is exclusive; an existing HAL owner must be stopped before
//! opening this line. Unknown or lost control makes the qualification stop.
//! It reads v1's slide only, once the board is positively v1 (`slide_wiring`,
//! #9865): until then, and on any other board, it opens no line and says
//! muted, until lamp-controls owns the slide.
use crate::{
    transport::WorkerChannels,
    wire::{Control, WorkerEvent},
};
use gpiocdev::{
    Request,
    line::{Bias, Value},
};
use lamp_ipc::monotonic_us;
use std::{io, time::Duration};

/// How often a board not yet known is asked again.
const LOOK_EVERY_US: u64 = 1_000_000;

pub fn run(mut channels: WorkerChannels) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // The slide is read only once the board is positively v1; until then,
    // and on any other board, nothing is read and the voice is muted.
    let mut request = None;
    let mut settled = false;
    let mut said = None;
    let mut next_look = monotonic_us();
    channels.control.send(WorkerEvent::Ready)?;
    let mut last_control = monotonic_us();
    loop {
        if request.is_none() && !settled && monotonic_us() >= next_look {
            next_look = monotonic_us() + LOOK_EVERY_US;
            match crate::slide_wiring::on_this_lamp() {
                crate::slide_wiring::Board::V1 => {
                    request = Some(
                        Request::builder()
                            .on_chip("/dev/gpiochip1")
                            .with_line(9)
                            .with_consumer("lampOS-privacy")
                            .as_input()
                            .with_bias(Bias::PullUp)
                            .request()?,
                    );
                    settled = true;
                    if said.is_some() {
                        eprintln!("lamp-voice: the board is v1: the slide is read");
                    }
                }
                crate::slide_wiring::Board::NotV1(why) => {
                    settled = true;
                    eprintln!(
                        "lamp-voice: the slide is not v1's ({why}): no line is read and the voice stays muted; lamp-controls reads it with LAMP_PRIVACY_CONTROLS=on"
                    );
                }
                crate::slide_wiring::Board::Unknown(why) => {
                    if said.as_ref() != Some(&why) {
                        eprintln!(
                            "lamp-voice: the board is not yet known ({why}): no line is read and the voice stays muted, asked again every second"
                        );
                        said = Some(why);
                    }
                }
            }
        }
        for _ in 0..16 {
            match channels.control.receive()? {
                Some(Control::Stop) => return Ok(()),
                Some(Control::Authority { .. }) => last_control = monotonic_us(),
                Some(
                    Control::StartCapture
                    | Control::ConnectReference { .. }
                    | Control::ProviderOutputCapacity { .. }
                    | Control::RingHold { .. }
                    | Control::NameGrant { .. }
                    | Control::CheckLink
                    | Control::AirSaid { .. },
                ) => {
                    return Err(io::Error::other("invalid privacy worker command").into());
                }
                None => break,
            }
        }
        if monotonic_us().saturating_sub(last_control) > 250_000 {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "privacy controller lease expired",
            )
            .into());
        }
        // No active-low flag was requested: Inactive is electrical low => mute.
        // A slide that is not v1's is never read: muted.
        let muted = match &request {
            Some(request) => request.value(9)? == Value::Inactive,
            None => true,
        };
        channels.control.send(WorkerEvent::Privacy {
            receipt: None,
            acquired_at_us: monotonic_us(),
            muted,
        })?;
        std::thread::sleep(Duration::from_millis(5));
    }
}
