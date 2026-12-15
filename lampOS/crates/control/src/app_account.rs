//! `account.request` on the app socket: an installed app with the `account` grant asks the lamp to make one of the
//! Autonomous API calls its manifest names, for its owner (`docs/apps.md`, "Account calls"). The door judges the ask
//! here, with the lamp's fixed list the peer was read with (built-in apps only), never the app's word: the grant, the shape (`id`, `op`,
//! `method`, `path` and an optional `body`, no other field and so no header), then
//! [`lamp_skills::app_account::check_request`]. A checked request goes to the backend function and what comes back is
//! checked again ([`lamp_skills::app_account::check_answer`]: never a redirect, at most 48 KiB) before the app sees it.
//!
//! The call itself is `lamp-cloud`'s, with the lamp's key which the app never holds, reached over the bus by
//! [`crate::account_bridge`]; with no bridge (no bus) the product answers `unavailable`.
use crate::app_socket::AppPeer;
use crate::protocol::{Error, ErrorCode};
use lamp_skills::app_account::{Checked, Request, check_answer, check_request};
use serde_json::{Map, Value, json};

/// The op, on the app socket only.
pub const OP: &str = "account.request";
/// What an app without the grant, or with no list, is told.
pub const NOT_GRANTED: &str = "not granted: account";
/// What the app is told while no backend is wired.
pub const NOT_ON: &str = "the lamp's account calls are not on yet";

/// One checked request made: the backend's status and its answer, or why it could not be made. The body is the answer's
/// JSON as received.
pub type Made = Result<(u16, Vec<u8>), String>;

/// Whether `frame` is an `account.request`.
pub fn is_ours(frame: &Map<String, Value>) -> bool {
    frame.get("op").and_then(Value::as_str) == Some(OP)
}

fn refuse(re: u64, code: ErrorCode, why: &str) -> Value {
    crate::protocol::refused(Some(re), &Error::new(code, why))
}

/// What the door does with an `account.request`: refuse it with `Reply`, or make `Call` (the frame's id, then the
/// checked request) and [`finish`] it with what comes back.
pub enum Step {
    Reply(Value),
    Call(u64, Checked),
}

/// Judges app `app`'s `account.request` `frame` before any call: `None` is a frame with no id, the door's to refuse.
pub fn prepare(app: &AppPeer, frame: &Map<String, Value>) -> Option<Step> {
    let re = frame.get("id").and_then(Value::as_u64)?;
    if app.account.is_empty() {
        return Some(Step::Reply(refuse(re, ErrorCode::NoGrant, NOT_GRANTED)));
    }
    let mut fields = frame.clone();
    fields.remove("id");
    fields.remove("op");
    let request: Request = match serde_json::from_value(Value::Object(fields)) {
        Ok(request) => request,
        Err(error) => {
            return Some(Step::Reply(refuse(
                re,
                ErrorCode::BadRequest,
                &format!("account.request takes method, path and body: {error}"),
            )));
        }
    };
    Some(match check_request(&app.account, &request) {
        // The lamp's fixed calls take no body and the call sends none: one is refused, never dropped silently.
        Ok(Checked { body: Some(_), .. }) => Step::Reply(refuse(
            re,
            ErrorCode::BadRequest,
            "these account calls take no body",
        )),
        Ok(checked) => Step::Call(re, checked),
        Err(why) => Step::Reply(refuse(re, ErrorCode::BadRequest, &why)),
    })
}

/// The reply to the app for a call made: the backend's status and JSON, checked again (never a redirect, at most
/// 48 KiB), or `unavailable` with why not.
pub fn finish(re: u64, made: Made) -> Value {
    let (status, bytes) = match made {
        Ok(made) => made,
        Err(why) => return refuse(re, ErrorCode::Unavailable, &why),
    };
    if let Err(why) = check_answer(status, bytes.len()) {
        return refuse(re, ErrorCode::Unavailable, &why);
    }
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    crate::protocol::ok(re, json!({"status": status, "body": body}))
}

/// The answer to app `app`'s `account.request` `frame` with a synchronous `backend` (a test's): `None` is a frame with
/// no id; with no backend the answer is `unavailable`.
pub fn answer(
    app: &AppPeer,
    frame: &Map<String, Value>,
    backend: Option<&dyn Fn(&Checked) -> Made>,
) -> Option<Value> {
    Some(match prepare(app, frame)? {
        Step::Reply(reply) => reply,
        Step::Call(re, checked) => match backend {
            None => refuse(re, ErrorCode::Unavailable, NOT_ON),
            Some(backend) => finish(re, backend(&checked)),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_skills::app_account::{Call, MOST_ANSWER};
    use std::cell::RefCell;

    fn peer(calls: &[(&str, &str)]) -> AppPeer {
        AppPeer {
            name: "radio-drama".into(),
            title: "Radio drama".into(),
            version: "1.0.0".into(),
            client: "app:radio-drama".into(),
            grants: Default::default(),
            remember: false,
            net: false,
            doctor: Default::default(),
            account: calls
                .iter()
                .map(|(method, path)| Call {
                    method: (*method).into(),
                    path: (*path).into(),
                })
                .collect(),
        }
    }

    fn frame(value: Value) -> Map<String, Value> {
        let Value::Object(map) = value else {
            panic!("an object")
        };
        map
    }

    fn code(reply: &Value) -> &str {
        reply["error"]["code"].as_str().unwrap_or("")
    }

    #[test]
    fn a_request_the_list_names_reaches_the_backend_and_its_answer_comes_back() {
        let app = peer(&[("GET", "/radio-drama/*")]);
        let seen = RefCell::new(Vec::new());
        let fake = |checked: &Checked| -> Made {
            seen.borrow_mut()
                .push((checked.method, checked.path.clone(), checked.body.clone()));
            Ok((200, br#"{"episodes":[1,2]}"#.to_vec()))
        };
        let reply = answer(
            &app,
            &frame(json!({"id": 4, "op": OP, "method": "GET", "path": "/radio-drama/episodes"})),
            Some(&fake),
        )
        .unwrap();
        assert_eq!(reply["re"], 4);
        assert_eq!(reply["ok"], true);
        assert_eq!(reply["status"], 200);
        assert_eq!(reply["body"], json!({"episodes": [1, 2]}));
        assert_eq!(
            *seen.borrow(),
            vec![("GET", "/radio-drama/episodes".to_owned(), None)]
        );
    }

    #[test]
    fn an_app_with_no_list_is_not_granted_and_the_backend_is_not_asked() {
        let fake = |_: &Checked| -> Made { panic!("asked") };
        let reply = answer(
            &peer(&[]),
            &frame(json!({"id": 1, "op": OP, "method": "GET", "path": "/radio-drama/x"})),
            Some(&fake),
        )
        .unwrap();
        assert_eq!(code(&reply), "no_grant");
    }

    #[test]
    fn a_hostile_request_never_reaches_the_backend() {
        let app = peer(&[("GET", "/radio-drama/*"), ("POST", "/radio-drama/episodes")]);
        let fake = |_: &Checked| -> Made { panic!("asked") };
        for hostile in [
            json!({"method": "GET", "path": "/radio-drama/../account"}),
            json!({"method": "GET", "path": "/radio-drama/%2e%2e/account"}),
            json!({"method": "GET", "path": "/radio-drama/%252e%252e/account"}),
            json!({"method": "GET", "path": "//evil.example/radio-drama/x"}),
            json!({"method": "GET", "path": "http://evil.example/radio-drama/x"}),
            json!({"method": "GET", "path": "/radio-drama/x\r\nAuthorization: stolen"}),
            json!({"method": "GET", "path": "/radio-drama/x", "headers": {"Authorization": "Bearer stolen"}}),
            json!({"method": "GET", "path": "/radio-drama/x", "authorization": "Bearer stolen"}),
            json!({"method": "DELETE", "path": "/radio-drama/episodes"}),
            json!({"method": "GET", "path": "/billing/x"}),
            json!({"method": "GET"}),
            json!({"path": "/radio-drama/x"}),
            json!({"method": "GET", "path": "/radio-drama/x", "body": {"a": 1}}),
        ] {
            let mut ask = hostile.as_object().unwrap().clone();
            ask.insert("id".into(), json!(2));
            ask.insert("op".into(), json!(OP));
            let reply = answer(&app, &ask, Some(&fake)).unwrap();
            assert_eq!(code(&reply), "bad_request", "{hostile}");
        }
    }

    #[test]
    fn a_frame_with_no_id_is_the_doors_to_refuse() {
        let app = peer(&[("GET", "/radio-drama/*")]);
        assert!(
            answer(
                &app,
                &frame(json!({"op": OP, "method": "GET", "path": "/radio-drama/x"})),
                None
            )
            .is_none()
        );
    }

    #[test]
    fn with_no_backend_wired_the_app_is_told_unavailable() {
        let app = peer(&[("GET", "/radio-drama/*")]);
        let reply = answer(
            &app,
            &frame(json!({"id": 3, "op": OP, "method": "GET", "path": "/radio-drama/x"})),
            None,
        )
        .unwrap();
        assert_eq!(code(&reply), "unavailable");
        assert_eq!(reply["error"]["why"], NOT_ON);
    }

    #[test]
    fn a_redirect_or_a_huge_answer_or_a_failed_call_is_not_handed_to_the_app() {
        let app = peer(&[("GET", "/radio-drama/*")]);
        let ask = frame(json!({"id": 5, "op": OP, "method": "GET", "path": "/radio-drama/x"}));
        let redirect =
            |_: &Checked| -> Made { Ok((302, br#"{"location":"https://evil.example"}"#.to_vec())) };
        let huge = |_: &Checked| -> Made { Ok((200, vec![b' '; MOST_ANSWER + 1])) };
        let failed = |_: &Checked| -> Made { Err("the backend did not answer".into()) };
        for backend in [&redirect as &dyn Fn(&Checked) -> Made, &huge, &failed] {
            let reply = answer(&app, &ask, Some(backend)).unwrap();
            assert_eq!(code(&reply), "unavailable");
            assert!(
                reply.get("body").is_none() && reply.get("status").is_none(),
                "{reply}"
            );
        }
    }

    #[test]
    fn a_body_is_refused_and_an_error_status_comes_back_as_it_is() {
        let app = peer(&[("POST", "/radio-drama/episodes")]);
        let fake = |checked: &Checked| -> Made {
            assert!(checked.body.is_none());
            Ok((422, br#"{"error":"title taken"}"#.to_vec()))
        };
        let with = answer(&app, &frame(json!({"id": 6, "op": OP, "method": "POST", "path": "/radio-drama/episodes", "body": {"title": "one"}})), Some(&fake)).unwrap();
        assert_eq!(with["ok"], false);
        assert!(with["error"]["why"].as_str().unwrap().contains("no body"));
        let reply = answer(
            &app,
            &frame(json!({"id": 7, "op": OP, "method": "POST", "path": "/radio-drama/episodes"})),
            Some(&fake),
        )
        .unwrap();
        assert_eq!(reply["ok"], true);
        assert_eq!(reply["status"], 422);
        assert_eq!(reply["body"]["error"], "title taken");
    }
}
