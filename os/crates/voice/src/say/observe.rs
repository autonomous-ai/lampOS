//! Content-free command receipts, emitted only after the final reply attempt.
use super::{Outcome, Request, Words};
use pai_ipc::actions_done::{Call, Reporter};
use pai_msgs::{ActionOutcome, ActionReason};
use std::{io::Write, os::unix::net::UnixStream};

type Result = (ActionOutcome, Option<ActionReason>);

pub(super) struct Client {
    reporter: Reporter,
    call: Option<Call>,
}

impl Client {
    pub(super) fn new(reporter: &Reporter, stream: &UnixStream) -> Self {
        Self {
            reporter: reporter.clone(),
            call: Some(reporter.begin_stream(stream, "unknown")),
        }
    }

    pub(super) fn next(&self, stream: &UnixStream) -> Self {
        Self::new(&self.reporter, stream)
    }

    pub(super) fn operation(&mut self, request: &Request) {
        let operation = match request.words {
            Words::Note(_) => "note",
            Words::Text(_) => "text",
            Words::Quoted(_) => "quoted",
            Words::Agent { .. } => "agent",
            Words::Made(_) => "made",
            Words::From(_) => "from",
            Words::SoundAt(_) | Words::Sound(_) => "sound",
            Words::Recording(_) => "recording",
            Words::Cached(_) => "cached",
            Words::Exact(_) | Words::ExactSound { .. } => "exact",
            Words::ClipAt(_) => "clip",
            Words::TurnStart { .. } => "turn_start",
            Words::TurnEnd(_) => "turn_end",
            Words::Listen(true) => "listen_on",
            Words::Listen(false) => "listen_off",
            Words::Stream { .. } => "stream",
            Words::TaskYes => "task_yes",
        };
        if let Some(call) = self.call.as_mut() {
            call.operation(operation);
        }
    }

    pub(super) fn reply(&mut self, stream: &mut UnixStream, outcome: &Outcome) {
        if writeln!(stream, "{}", outcome.line()).is_err() {
            self.finish_as(ActionOutcome::Failed, Some(ActionReason::Io));
        } else {
            let (outcome, reason) = result(outcome);
            self.finish_as(outcome, reason);
        }
    }

    pub(super) fn finish_as(&mut self, outcome: ActionOutcome, reason: Option<ActionReason>) {
        if let Some(call) = self.call.take() {
            call.finish(outcome, reason);
        }
    }

    /// The stream holder returns only after its final write attempt. Keep its
    /// result here; neither the outcome's words nor an I/O error is published.
    pub(super) fn stream(mut self, hold: impl FnOnce() -> crate::speaker_stream::Reply) {
        let reply = hold();
        if reply.written.is_err() {
            self.finish_as(ActionOutcome::Failed, Some(ActionReason::Io));
        } else {
            let (outcome, reason) = result(&reply.outcome);
            self.finish_as(outcome, reason);
        }
    }
}

fn result(outcome: &Outcome) -> Result {
    match outcome {
        Outcome::Spoken
        | Outcome::Ended
        | Outcome::Muted
        | Outcome::Lifted(_)
        | Outcome::NothingHeld => (ActionOutcome::Done, None),
        // Refused also covers a lost owner channel and file/I/O failures;
        // its private words cannot establish a fixed permission-denial cause.
        Outcome::Refused(_) => (ActionOutcome::Refused, Some(ActionReason::Uncertain)),
        Outcome::Expired | Outcome::ReminderExpiredInSpeech => {
            (ActionOutcome::Refused, Some(ActionReason::Expired))
        }
        Outcome::Unsaid(_) => (ActionOutcome::Refused, Some(ActionReason::Interrupted)),
        Outcome::Dropped(_) => (ActionOutcome::Failed, Some(ActionReason::Interrupted)),
    }
}

#[cfg(test)]
mod tests;
