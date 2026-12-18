//! The mood/gaze datagram intake shared by the servo loop and socket tests.
//! A receipt is the decision made here, never a claim that a motor moved.

use super::{
    Asker, Gesture, Heard, heard_command, kept_of,
    senders::{Judge, Kind},
};
use pai_bus::caller::Caller;
use pai_ipc::actions_done::{Call, Reporter};
use pai_msgs::{ActionCaller, ActionOutcome, ActionReason};
use std::{cell::RefCell, io, os::unix::net::UnixDatagram};

/// Requests read from the socket in one step, and from the topic: a flood on
/// either leaves the other its share, and a step's intake never grows past
/// the sum, so a stop, a hand on the lamp and a let-go, read in the same
/// step, wait for at most this many requests. The split is exact only when
/// the socket has the 32 waiting; with fewer, the topic takes the rest of the
/// sum, so each number is a share, and only the sum is the bound.
pub(super) const SOCKET_EACH_STEP: usize = 32;
pub(super) const TOPIC_EACH_STEP: usize = 16;

/// The `body/request` topic: the same requests as the mood socket, each with
/// the sender the kernel named for its datagram.
pub(super) struct Requests(pai_bus::Subscriber);

impl Requests {
    pub const TOPIC: &'static str = "body/request";

    pub fn on(bus: &pai_bus::Bus) -> io::Result<Self> {
        bus.subscribe_passing_callers(Self::TOPIC, "pai_body")
            .map(Self)
    }

    /// The next request, copied into `buffer`, and who sent it; `None` when
    /// nothing waits. One longer than `buffer` is refused (`InvalidData`),
    /// as a datagram on the socket is.
    pub fn next(&mut self, buffer: &mut [u8]) -> io::Result<Option<(usize, Option<Caller>)>> {
        let Some((message, sender)) = self.0.recv_from(std::time::Duration::ZERO)? else {
            return Ok(None);
        };
        let Some(room) = buffer.get_mut(..message.payload.len()) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        room.copy_from_slice(&message.payload);
        Ok(Some((message.payload.len(), sender)))
    }
}

pub(super) struct Door {
    socket: UnixDatagram,
    reporter: Reporter,
    /// Who may ask, when the socket passes credentials (`Door::judging`):
    /// a datagram whose sender is not let in is refused before it is read.
    judge: Option<RefCell<Judge>>,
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
    Seen(pai_body::gaze::Seen),
    Invalid,
}

impl Door {
    /// The reporter is initialized once, outside the servo loop, one per socket.
    pub fn new(socket: UnixDatagram, reporter: Reporter) -> Self {
        Self {
            socket,
            reporter,
            judge: None,
        }
    }

    /// A door whose `socket` was bound passing credentials
    /// (`pai_ipc::caller::bind_passing_credentials`) and which lets in only
    /// the senders `judge` allows.
    pub fn judging(socket: UnixDatagram, reporter: Reporter, judge: Judge) -> Self {
        Self {
            socket,
            reporter,
            judge: Some(RefCell::new(judge)),
        }
    }

    /// The turned-away count, as a line, when it is due.
    pub fn said(&self, now: std::time::Instant) -> Option<String> {
        self.judge.as_ref()?.borrow_mut().said(now)
    }

    fn receive(
        &self,
        buffer: &mut [u8],
        operation: &'static str,
    ) -> io::Result<(usize, Call, Option<Caller>)> {
        let read = if self.judge.is_some() {
            pai_bus::caller::recv_with_caller(&self.socket, buffer)
        } else {
            self.socket.recv(buffer).map(|length| (length, None))
        };
        match read {
            Ok((length, caller)) => Ok((
                length,
                self.reporter.begin(ActionCaller::Unknown, operation),
                caller,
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
        moves: &pai_body::moves::Loaded,
        sent: &mut pai_body::moves::Sent,
        arbitration: bool,
        held: Option<Gesture>,
    ) -> io::Result<MoodIntake> {
        let (length, call, peer) = self.receive(buffer, "unknown")?;
        self.decided(
            &buffer[..length],
            peer,
            call,
            moves,
            sent,
            arbitration,
            held,
        )
    }

    /// A request that came another way than the socket (the `body/request`
    /// topic), with the sender the bus named for it: judged as a datagram is.
    pub fn mood_from(
        &self,
        bytes: &[u8],
        caller: Option<Caller>,
        moves: &pai_body::moves::Loaded,
        sent: &mut pai_body::moves::Sent,
        arbitration: bool,
        held: Option<Gesture>,
    ) -> io::Result<MoodIntake> {
        let call = self.reporter.begin(ActionCaller::Unknown, "unknown");
        self.decided(bytes, caller, call, moves, sent, arbitration, held)
    }

    #[allow(clippy::too_many_arguments)]
    fn decided(
        &self,
        bytes: &[u8],
        caller: Option<Caller>,
        mut call: Call,
        moves: &pai_body::moves::Loaded,
        sent: &mut pai_body::moves::Sent,
        arbitration: bool,
        held: Option<Gesture>,
    ) -> io::Result<MoodIntake> {
        let length = bytes.len();
        let who = match &self.judge {
            Some(judge) => match judge.borrow_mut().allow(caller.as_ref(), Kind::of(bytes)) {
                Ok(who) => Some(who),
                Err(refusal) => {
                    call.finish(ActionOutcome::Refused, Some(ActionReason::NotAllowed));
                    return Ok(MoodIntake {
                        length,
                        heard: Heard::Dropped(format!(
                            "a request from a sender the body does not serve ({})",
                            refusal.text()
                        )),
                        asker: Asker::default(),
                        selection: None,
                    });
                }
            },
            None => None,
        };
        let (heard, mut asker, operation) = heard_command(bytes, moves, sent, arbitration);
        if let (Some(judge), Some(who)) = (&self.judge, who) {
            // What it may claim is the sender's ceiling, not its payload's.
            let claimed = asker.priority();
            let (priority, replace, _) = judge.borrow_mut().clamp(who, claimed, asker.replace);
            if priority != claimed || asker.priority.is_some() {
                asker.priority = Some(priority);
            }
            asker.replace = replace;
        }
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
        let (length, call, _) = self.receive(buffer, "gaze")?;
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
