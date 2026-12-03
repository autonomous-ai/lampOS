//! The mood/gaze datagram intake shared by the servo loop and socket tests.
//! A receipt is the decision made here, never a claim that a motor moved.

use super::{Asker, Gesture, Heard, heard_command, held_to, kept_of, sight_from};
use lamp_ipc::{
    actions_done::{Call, Reporter},
    caller::{self, Caller},
};
use lamp_msgs::{ActionCaller, ActionOutcome, ActionReason};
use std::{io, os::unix::net::UnixDatagram};

pub(super) struct Door {
    socket: UnixDatagram,
    caller_caps: bool,
    lampos: Option<u32>,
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
    pub cut: Option<(
        String,
        lamp_body::moves::Priority,
        lamp_body::moves::Priority,
    )>,
    pub selection: Option<Selection>,
}

pub(super) enum GazeIntake {
    Seen(lamp_body::gaze::Seen),
    Denied(Option<Caller>),
    Invalid,
}

impl Door {
    /// The socket and its existing credential setup are unchanged. The
    /// reporter is initialized once, outside the servo loop, one per socket.
    pub fn new(
        socket: UnixDatagram,
        caller_caps: bool,
        lampos: Option<u32>,
        reporter: Reporter,
    ) -> Self {
        Self {
            socket,
            caller_caps,
            lampos,
            reporter,
        }
    }

    fn receive(
        &self,
        buffer: &mut [u8],
        operation: &'static str,
    ) -> io::Result<(usize, Option<Caller>, Call)> {
        // Credential lookup already reads /proc under --caller-caps. Do
        // not turn it on for observation: with caps off the caller stays
        // Unknown, with no new filesystem I/O in the 20 ms servo loop.
        let received = if self.caller_caps {
            caller::recv_with_caller(&self.socket, buffer)
        } else {
            self.socket.recv(buffer).map(|length| (length, None))
        };
        match received {
            Ok((length, caller)) => {
                let call = self
                    .reporter
                    .begin(Reporter::caller(caller.as_ref()), operation);
                Ok((length, caller, call))
            }
            Err(error) => {
                // InvalidData means recv_with_caller consumed a truncated
                // datagram. WouldBlock and other transport errors do not
                // establish a consumed command and must not mint receipts.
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
        let (length, caller, mut call) = self.receive(buffer, "unknown")?;
        let (heard, asker, operation) = heard_command(&buffer[..length], moves, sent, arbitration);
        call.operation(operation);
        let (asker, cut) = if self.caller_caps && matches!(heard, Heard::Gesture(_)) {
            held_to(asker, caller.as_ref(), self.lampos, arbitration)
        } else {
            (asker, None)
        };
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
            Heard::Dropped(_) | Heard::Refused(_, _) | Heard::Unknown(_) => {
                (None, Some(ActionReason::BadRequest))
            }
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
            cut,
            selection,
        })
    }

    pub fn gaze(&self, buffer: &mut [u8]) -> io::Result<GazeIntake> {
        let (length, caller, call) = self.receive(buffer, "gaze")?;
        if self.caller_caps && !sight_from(caller.as_ref(), self.lampos) {
            call.finish(ActionOutcome::Refused, Some(ActionReason::NotAllowed));
            return Ok(GazeIntake::Denied(caller));
        }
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
