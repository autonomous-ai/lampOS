//! Optional, content-free receipts for the run door (`control.sock`).
//! A ticket follows its terminal reply through the existing outbox; request
//! IDs never index tickets, so duplicate wire IDs remain independent calls.
use futures_util::{Sink, SinkExt as _};
use lamp_ipc::actions_done::{Call, Reporter};
use lamp_msgs::{ActionCaller, ActionOutcome, ActionReason, ActionServer};
use serde_json::Value;
use tokio_tungstenite::tungstenite::Message;

/// The existing outbox's value, optionally owning one terminal receipt.
/// Each deferred task moves its ticket into its one existing reply item;
/// there is no separate queue or pending table for receipts.
pub(crate) struct Outgoing {
    pub value: Value,
    pub receipt: Option<Call>,
}

impl From<Value> for Outgoing {
    fn from(value: Value) -> Self {
        Self {
            value,
            receipt: None,
        }
    }
}

impl Outgoing {
    /// Finish only after the writer has tried to flush the final reply.
    /// Cancellation drops the ticket as failed/interrupted, never as success.
    pub async fn send<S: Sink<Message> + Unpin>(self, socket: &mut S) -> Result<(), S::Error> {
        let sent = socket.send(Message::text(self.value.to_string())).await;
        if let Some(receipt) = self.receipt {
            let (outcome, reason) = if sent.is_err() {
                (ActionOutcome::Failed, Some(ActionReason::Io))
            } else {
                result(&self.value)
            };
            receipt.finish(outcome, reason);
        }
        sent
    }
}

pub(crate) fn begin(reporter: Option<&Reporter>, authenticated: bool, frame: &str) -> Option<Call> {
    let reporter = reporter.filter(|reporter| reporter.enabled())?;
    let caller = if authenticated {
        ActionCaller::Skill
    } else {
        ActionCaller::Unknown
    };
    let mut call = reporter.begin(caller, "unknown");
    // Skip even the small header parse with receipts disabled or a frame
    // beyond the run door's cap. Arguments are never retained here.
    if frame.len() <= crate::server::FRAME_MAX {
        call.operation(operation(frame));
    }
    Some(call)
}

fn operation(frame: &str) -> &'static str {
    #[derive(serde::Deserialize)]
    struct Named<'a> {
        #[serde(borrow)]
        op: Option<&'a str>,
    }
    let named = serde_json::from_str::<Named<'_>>(frame).ok();
    let name = named.and_then(|named| named.op);
    // The shared schema returns a literal code, never the input string.
    name.and_then(|name| ActionServer::Control.operation(name))
        .unwrap_or("unknown")
}

fn result(reply: &Value) -> (ActionOutcome, Option<ActionReason>) {
    if reply.get("ok").and_then(Value::as_bool) == Some(true) {
        return (ActionOutcome::Done, None);
    }
    if reply.get("ok").and_then(Value::as_bool) != Some(false) {
        return (ActionOutcome::Failed, Some(ActionReason::Internal));
    }
    // Read fixed protocol codes alone. The part's refusal words may contain
    // private inputs, names or downstream errors and never enter a receipt.
    let reason = match reply["error"]["code"].as_str() {
        Some("bad_request") => ActionReason::BadRequest,
        Some("busy" | "preparing") => ActionReason::Busy,
        Some("rate") => ActionReason::Limit,
        Some("unavailable" | "off") => ActionReason::Unavailable,
        Some("lease_lost") => ActionReason::Expired,
        Some(
            "unpaired" | "no_hello" | "no_grant" | "no_lease" | "quiet_hours" | "private"
            | "paused" | "asleep",
        ) => ActionReason::NotAllowed,
        // `refused` also covers downstream I/O and missing sockets. Keep the
        // coarse refusal, but neither it nor an unknown code proves a denial.
        _ => ActionReason::Uncertain,
    };
    (ActionOutcome::Refused, Some(reason))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn all_protocol_operation_names_have_fixed_receipt_names() {
        let source = include_str!("journal.rs");
        let names = source
            .split("pub fn op_name(op:")
            .nth(1)
            .unwrap()
            .split("pub fn went(op:")
            .next()
            .unwrap();
        for line in names.lines().filter(|line| line.contains("=> \"")) {
            let name = line.split('"').nth(1).unwrap();
            assert_eq!(
                operation(&json!({"op": name, "args": "private"}).to_string()),
                name
            );
        }
        for frame in [
            "bad private JSON",
            "{}",
            "[]",
            r#"{"op":"private-unknown","person":"private"}"#,
        ] {
            assert_eq!(operation(frame), "unknown");
        }
    }

    #[test]
    fn only_fixed_codes_choose_the_reason_never_refusal_words() {
        for (code, reason) in [
            ("bad_request", ActionReason::BadRequest),
            ("busy", ActionReason::Busy),
            ("preparing", ActionReason::Busy),
            ("rate", ActionReason::Limit),
            ("unavailable", ActionReason::Unavailable),
            ("off", ActionReason::Unavailable),
            ("lease_lost", ActionReason::Expired),
            ("unpaired", ActionReason::NotAllowed),
            ("no_hello", ActionReason::NotAllowed),
            ("no_grant", ActionReason::NotAllowed),
            ("no_lease", ActionReason::NotAllowed),
            ("quiet_hours", ActionReason::NotAllowed),
            ("private", ActionReason::NotAllowed),
            ("paused", ActionReason::NotAllowed),
            ("asleep", ActionReason::NotAllowed),
            ("refused", ActionReason::Uncertain),
            ("private-unknown-code", ActionReason::Uncertain),
        ] {
            assert_eq!(
                result(&json!({"ok": false, "error": {"code": code, "why": "private words"}})),
                (ActionOutcome::Refused, Some(reason))
            );
        }
        assert_eq!(result(&json!({"ok": true})), (ActionOutcome::Done, None));
        assert_eq!(
            result(&json!({"ok": false, "error": {"why": "private words"}})),
            (ActionOutcome::Refused, Some(ActionReason::Uncertain))
        );
        assert_eq!(
            result(&json!({"ev": "welcome"})),
            (ActionOutcome::Failed, Some(ActionReason::Internal))
        );
    }
}
