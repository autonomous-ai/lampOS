//! `think/slow`: a job for the lamp's agent, `{"task": …}` answered at once
//! with `{"task_id": …}`; its progress is the bus's own `tasks/step` and
//! `tasks/status` topics, which the bridge forwards as they are (never
//! rewritten).
//!
//! A stub: the team's Builder #4 writes this module (on a branch based on
//! this one). Its two hooks:
//!
//! - [`service`] is called for every `think/slow` call with the request
//!   object; `Ok(answer)` is the response as it is (an `error` of the
//!   agent's or lamp-tasks' own included), `Err(why)` fails the call: the
//!   client is told a `serviceCallFailure` with `why`.
//! - [`publish_event`] puts one JSON value on the bridge-made channel
//!   [`EVENTS_TOPIC`], to every client subscribed to it, as `camera/jpeg` is
//!   made: nothing goes on the bus, and nothing is kept for a later
//!   subscriber.
use serde_json::Value;

/// The bridge-made channel for think slow's own events.
pub const EVENTS_TOPIC: &str = "think/slow/events";

/// One `think/slow` call. Until it is written, the call fails: `not yet`.
pub async fn service(req: Value) -> Result<Value, String> {
    let _ = req;
    Err("not yet".to_owned())
}

/// Send `event` to every client subscribed to [`EVENTS_TOPIC`] now.
pub fn publish_event(event: &Value) {
    crate::feeds::publish_made(crate::feeds::Made::ThinkSlowEvents, event);
}
