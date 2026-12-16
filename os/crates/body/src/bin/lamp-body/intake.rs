//! The mood/gaze datagram intake shared by the servo loop and socket tests.
//! A receipt is the decision made here, never a claim that a motor moved.

use super::{Asker, Gesture, Heard, heard_command, kept_of};
use lamp_ipc::actions_done::{Call, Reporter};
use lamp_msgs::{ActionCaller, ActionOutcome, ActionReason};
use std::{io, os::unix::net::UnixDatagram};

pub(super) struct Door {
    socket: UnixDatagram,
    reporter: Reporter,
}

pub(super) struct Selection {
    pub kept: Gesture,
    pub dropped: Option<(&'static str, &'static str)>,
}

pub(super) struct MoodIntake {
    pub length: usize,
    pub heard: Heard,
    pub asker: Asker,
    pub selection: Option<Selection>,
}

pub(super) enum GazeIntake {
    Seen(lamp_body::gaze::Seen),
    Invalid,
}

impl Door {
    /// The reporter is initialized once, outside the servo loop, one per socket.
    pub fn new(socket: UnixDatagram, reporter: Reporter) -> Self {
        Self { socket, reporter }
    }

    fn receive(&self, buffer: &mut [u8], operation: &'static str) -> io::Result<(usize, Call)> {
        match self.socket.recv(buffer) {
            Ok(length) => Ok((
                length,
                self.reporter.begin(ActionCaller::Unknown, operation),
            )),
            Err(error) => {
                // Only invalid data counts as a consumed, refused request.
                if error.kind() == io::ErrorKind::InvalidData {
                    self.reporter
                        .begin(ActionCaller::Unknown, operation)
                        .finish(ActionOutcome::Refused, Some(ActionReason::BadRequest));
                }
                Err(error)
            }
        }
    }

    pub fn mood(
        &self,
        buffer: &mut [u8],
        moves: &lamp_body::moves::Loaded,
        sent: &mut lamp_body::moves::Sent,
        arbitration: bool,
        held: Option<Gesture>,
    ) -> io::Result<MoodIntake> {
        let (length, mut call) = self.receive(buffer, "unknown")?;
        let (heard, asker, operation) = heard_command(&buffer[..length], moves, sent, arbitration);
        call.operation(operation);
        let (selection, reason) = match &heard {
            Heard::Gesture(clip) => {
                let asked = (*clip, asker.priority());
                let (kept, dropped) = kept_of(held, asked, arbitration);
                (
                    Some(Selection { kept, dropped }),
                    (kept != asked).then_some(ActionReason::Busy),
                )
            }
            // The old parser's refusal text can contain arbitrary names
            // and content. All unplayable/malformed requests get the same
            // coarse code, without interpreting or copying that text.
            Heard::Dropped(_) | Heard::Refused(_, _) => (None, Some(ActionReason::BadRequest)),
            Heard::Mood(_, _) | Heard::Quiet(_) => (None, None),
        };
        // The returned selection is the one the loop applies. A later
        // command or the motion guard may supersede it; that is not a
        // second intake and does not revise this acceptance receipt.
        call.finish(
            if reason.is_some() {
                ActionOutcome::Refused
            } else {
                ActionOutcome::Done
            },
            reason,
        );
        Ok(MoodIntake {
            length,
            heard,
            asker,
            selection,
        })
    }

    pub fn gaze(&self, buffer: &mut [u8]) -> io::Result<GazeIntake> {
        let (length, call) = self.receive(buffer, "gaze")?;
        match serde_json::from_slice(&buffer[..length]) {
            Ok(seen) => {
                call.finish(ActionOutcome::Done, None);
                Ok(GazeIntake::Seen(seen))
            }
            Err(_) => {
                call.finish(ActionOutcome::Refused, Some(ActionReason::BadRequest));
                Ok(GazeIntake::Invalid)
            }
        }
    }
}

#[cfg(test)]
#[path = "intake/tests.rs"]
mod tests;
