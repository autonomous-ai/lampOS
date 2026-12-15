//! A built-in app's account call, between `lamp-control` and `lamp-cloud` (#10720): control judges the app's request
//! against the lamp's fixed list and asks on `app_account/request`; cloud, which alone holds the lamp's key and the
//! HTTP client, checks it again, makes the call and answers on `app_account/answer`. Anyone on the lamp can write to the
//! bus, so cloud trusts nothing in a request but re-checks it against the same fixed list, and control takes an answer
//! only for an id it asked. A message is at most 60,000 bytes (`docs/bus.md`), so an answer's body is held to 48 KiB.
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

/// The most bytes of an answer's body that goes on the bus: a message is 60,000 bytes at most, with its envelope.
pub const MOST_BODY: usize = 48 * 1024;

/// One call an app asks for: its name, a method and a path of the app's fixed list (`lamp_skills::app_account`). No
/// body: none of the fixed calls takes one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppAccountRequest {
    /// Chosen by control, echoed in the answer.
    pub id: String,
    pub app: String,
    pub method: String,
    pub path: String,
}

/// The backend's answer to a call, or why there is none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppAccountAnswer {
    pub id: String,
    /// The backend's HTTP status; 0 when `why` says there was no answer.
    pub status: u16,
    /// The answer's JSON, `null` when it had none (an empty or redirected answer).
    #[serde(default)]
    pub body: Value,
    /// Why there is no answer, in a fixed phrase that holds neither the key nor the backend's address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl AppAccountRequest {
    pub const TYPE: &str = "lamp_msgs/AppAccountRequest";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "app_account/request";

    /// An ask, kept by nobody and good for 15 seconds, the longest a call waits.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event).lasting(Duration::from_secs(15))
    }
}

impl AppAccountAnswer {
    pub const TYPE: &str = "lamp_msgs/AppAccountAnswer";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "app_account/answer";

    /// An answer, kept by nobody and good for 15 seconds.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Event).lasting(Duration::from_secs(15))
    }
}

pub fn app_account_topics() -> Vec<(&'static str, Declaration)> {
    vec![
        (AppAccountRequest::TOPIC, AppAccountRequest::declaration()),
        (AppAccountAnswer::TOPIC, AppAccountAnswer::declaration()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_are_declared_and_found_and_an_answer_without_a_body_reads() {
        assert!(crate::declaration_of(AppAccountRequest::TOPIC).is_some());
        assert!(crate::declaration_of(AppAccountAnswer::TOPIC).is_some());
        let answer: AppAccountAnswer =
            serde_json::from_str(r#"{"id":"a","status":0,"why":"no connection"}"#).unwrap();
        assert_eq!(answer.body, Value::Null);
        assert_eq!(answer.why.as_deref(), Some("no connection"));
    }
}
