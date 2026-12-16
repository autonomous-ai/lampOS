//! Reject legacy memory writes without reading or forwarding their contents.
use crate::protocol::{Error, ErrorCode, refused};
use serde_json::{Map, Value};

pub const OP: &str = "apps.remember";
pub const OFF: &str = "remembering is off on this lamp";

pub fn is_ours(frame: &Map<String, Value>) -> bool {
    frame.get("op").and_then(Value::as_str) == Some(OP)
}

pub fn refusal(frame: &Map<String, Value>, connected: bool) -> Value {
    let id = frame.get("id").and_then(Value::as_u64);
    let error = if !connected {
        Error::new(ErrorCode::NoHello, "say hello first")
    } else if id.is_none() {
        Error::new(ErrorCode::BadRequest, "an op has an id and a name")
    } else {
        Error::new(ErrorCode::Off, OFF)
    };
    refused(id, &error)
}

/// What the door knows when the ask comes.
#[derive(Clone, Copy, Debug)]
pub struct Gates {
    /// Whether this server accepts writes.
    pub on: bool,
    /// The app's manifest asks `remember`.
    pub granted: bool,
    /// The privacy switch (or its lease lapsed): none counts as private.
    pub private: bool,
    /// A forget of the app's facts from a remove is still pending.
    pub forgetting: bool,
}
