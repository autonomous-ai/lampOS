//! An app's `account` calls: the lamp's FIXED list of Autonomous API methods and paths (the PM's placement on #10720,
//! after the server team's limits on #10592: not a list from the manifest, which an app could widen; read-only; built-in
//! apps only), and the check of one request against it. This module only READS and CHECKS; lamp-control's
//! `account.request` and the call itself with the lamp's key and `X-Lamp-App` header are later pieces.
//!
//! Nothing here rewrites a path: a path that is not already plain is refused, so no decoder, normaliser or URL parser
//! can disagree with the check about what it names. A path is ASCII segments of letters, digits and `._~-` between
//! single slashes. Refused whole: a `%` (so a double encoding too), `?`, `#`, `;`, `:`, `@`, `\`, a space or control
//! character, any non-ASCII character (a look-alike slash), an empty or dot segment, and a segment holding `..`.
//! A request carries a method, a path and a body: it has no headers to inject into, and a field it does not know is
//! refused.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

/// The grant an app asks for in its manifest; it takes effect only for a built-in app ([`BUILT_IN_APPS`]), and what it
/// lets the app call is [`fixed_for`], never anything the manifest says.
pub const GRANT: &str = "account";
/// Autonomous's own apps that the grant works for, by name. Every other app that asks for it gets no calls (`no_grant`).
pub const BUILT_IN_APPS: [&str; 1] = ["radio-drama"];
/// The calls built-in apps may make, `(method, path)`: radio-drama's three, exact (the server team's, #10720
/// c7729929700), under the cloud's `/api/v1/ai/v1`: list series, one series, play one episode (a POST that changes
/// nothing on the account and only returns the link). None takes a body: the call sends none. `{slug}` stands for one
/// plain segment, `{id24}` for 24 lowercase hex characters, and nothing else.
pub const FIXED_CALLS: [(&str, &str); 3] = [
    ("GET", "/radio-drama/series"),
    ("GET", "/radio-drama/series/{slug}"),
    ("POST", "/radio-drama/episodes/{id24}/play"),
];
/// A pattern segment for any one plain segment.
const SLUG: &str = "{slug}";
/// A pattern segment for 24 lowercase hex characters.
const ID24: &str = "{id24}";

/// What `app` may call for its owner: the fixed list for a built-in app, nothing for any other.
pub fn fixed_for(app: &str) -> Vec<Call> {
    if !BUILT_IN_APPS.contains(&app) {
        return Vec::new();
    }
    FIXED_CALLS
        .iter()
        .map(|(method, path)| Call {
            method: (*method).to_owned(),
            path: (*path).to_owned(),
        })
        .collect()
}
/// At most this many calls in a manifest.
pub const MOST_CALLS: usize = 16;
/// The longest path, in a manifest or a request.
pub const MOST_PATH: usize = 120;
/// The most bytes of a request's body, as the app sent it.
pub const MOST_BODY: usize = 16 * 1024;
/// The most bytes of an answer handed back to the app.
pub const MOST_ANSWER: usize = 48 * 1024;
/// The methods an app may name.
pub const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];
/// A segment, in any case and with `-` and `_` and one trailing `s` taken off, that no path may hold: the account
/// itself, billing, keys and tokens, sign-in, and other lamps and people. To be settled with the cloud team (#10592,
/// c7725893295); the list only grows.
pub const REFUSED_SEGMENTS: [&str; 34] = [
    "account",
    "admin",
    "apikey",
    "auth",
    "billing",
    "credential",
    "customer",
    "device",
    "invoice",
    "key",
    "lamp",
    "login",
    "logout",
    "member",
    "me",
    "oauth",
    "org",
    "organization",
    "password",
    "payment",
    "permission",
    "profile",
    "quota",
    "role",
    "secret",
    "session",
    "setting",
    "subscription",
    "team",
    "token",
    "usage",
    "user",
    "wallet",
    "webhook",
];

/// One call an app asks to make: a method and a path, `/radio-drama/episodes` or `/radio-drama/*` (anything below).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub method: String,
    pub path: String,
}

/// An app's `account.request` as it arrives: a method, a path and a body, nothing else.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub body: Option<Value>,
}

/// A request that passed: what lamp-cloud is to send, the body already serialised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub method: &'static str,
    pub path: String,
    pub body: Option<Vec<u8>>,
}

fn segment_ok(segment: &str) -> bool {
    let mut chars = segment.chars();
    let first = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    first
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '~' | '-'))
        && !segment.contains("..")
}

/// A segment names a refused resource by its stem too: `account.json` and `billing.` are `account` and `billing`,
/// and `userss` is `users`, so the name is read before the first `.`, with `-` and `_` dropped and every trailing `s` cut.
fn refused_segment(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or(segment);
    let plain: String = stem
        .chars()
        .filter(|c| !matches!(c, '-' | '_'))
        .flat_map(char::to_lowercase)
        .collect();
    let plain = plain.trim_end_matches('s');
    REFUSED_SEGMENTS.contains(&plain)
}

/// The path's literal segments, or why not. `wild` lets a last `*` stand for anything below.
fn segments(path: &str, wild: bool) -> Result<(Vec<&str>, bool), String> {
    segments_with(path, wild, true)
}

/// [`segments`], with the refused-name filter on or off: a request's `{slug}` value is the backend's own name for a
/// series and may be a word the filter refuses, so a request is filtered only on the segments the list names literally.
fn segments_with(path: &str, wild: bool, filter: bool) -> Result<(Vec<&str>, bool), String> {
    if path.len() > MOST_PATH {
        return Err(format!("path is at most {MOST_PATH} characters"));
    }
    let Some(rest) = path.strip_prefix('/') else {
        return Err(format!("path {path:?} starts with one /"));
    };
    let mut parts: Vec<&str> = rest.split('/').collect();
    let star = wild && parts.last() == Some(&"*");
    if star {
        parts.pop();
        if parts.is_empty() {
            return Err("a bare /* is every path: name a folder first".into());
        }
    }
    for part in &parts {
        if wild && (*part == SLUG || *part == ID24) {
            continue;
        }
        if !segment_ok(part) {
            return Err(format!(
                "path {path:?}: {part:?} is not a plain segment (letters, digits and . _ ~ - between single slashes)"
            ));
        }
        if filter && refused_segment(part) {
            return Err(format!(
                "path {path:?}: {part:?} is the account's own, billing, keys, sign-in or other lamps and people"
            ));
        }
    }
    Ok((parts, star))
}

/// Whether a list of calls is as the grant says (a fixed list's own test): the grant only with some, and each call a
/// known method and a plain path.
pub fn check(grants: &[String], calls: &[Call]) -> Result<(), String> {
    let has = grants.iter().any(|grant| grant == GRANT);
    if calls.is_empty() {
        return if has {
            Err(format!("the {GRANT} grant needs an {GRANT} list of calls"))
        } else {
            Ok(())
        };
    }
    if !has {
        return Err(format!("{GRANT} calls need the {GRANT} grant"));
    }
    if calls.len() > MOST_CALLS {
        return Err(format!("{GRANT}: at most {MOST_CALLS} calls"));
    }
    let mut seen = BTreeSet::new();
    for call in calls {
        if !METHODS.contains(&call.method.as_str()) {
            return Err(format!(
                "{GRANT}: method {:?} is not one of {}",
                call.method,
                METHODS.join(", ")
            ));
        }
        segments(&call.path, true).map_err(|why| format!("{GRANT}: {why}"))?;
        if !seen.insert((call.method.as_str(), call.path.as_str())) {
            return Err(format!("{GRANT}: {} {} twice", call.method, call.path));
        }
    }
    Ok(())
}

/// Whether the call's pattern names this request's own (already plain) path.
fn names(call: &Call, path: &str) -> bool {
    if call.path.contains('{') {
        let (pattern, plain): (Vec<&str>, Vec<&str>) =
            (call.path.split('/').collect(), path.split('/').collect());
        return pattern.len() == plain.len()
            && pattern.iter().zip(&plain).all(|(want, got)| match *want {
                SLUG => !got.is_empty(),
                ID24 => {
                    got.len() == 24 && got.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                }
                literal => literal == *got,
            });
    }
    match call.path.strip_suffix("/*") {
        Some(folder) => {
            path.len() > folder.len() + 1
                && path.starts_with(folder)
                && path[folder.len()..].starts_with('/')
        }
        None => call.path == path,
    }
}

/// One `account.request` against a list of calls (the lamp's fixed one): a known field set, a method and plain path the list names,
/// and a body only where the method takes one, within the cap. Refused with why, never rewritten.
pub fn check_request(calls: &[Call], request: &Request) -> Result<Checked, String> {
    let Some(method) = METHODS.iter().find(|known| **known == request.method) else {
        return Err(format!(
            "method {:?} is not one of {}",
            request.method,
            METHODS.join(", ")
        ));
    };
    segments_with(&request.path, false, false)?;
    let Some(call) = calls
        .iter()
        .find(|call| call.method == *method && names(call, &request.path))
    else {
        return Err(format!(
            "{method} {} is not in this app's account list",
            request.path
        ));
    };
    // A call with a `{slug}` or `{id24}` names its literal segments itself; any other list is filtered whole.
    if !call.path.contains('{') {
        segments(&request.path, false)?;
    }
    let body = match (&request.body, *method) {
        (None | Some(Value::Null), _) => None,
        (Some(_), "GET" | "DELETE") => return Err(format!("a {method} has no body")),
        (Some(value), _) => {
            let bytes = serde_json::to_vec(value).map_err(|error| format!("body: {error}"))?;
            if bytes.len() > MOST_BODY {
                return Err(format!("body is at most {MOST_BODY} bytes"));
            }
            Some(bytes)
        }
    };
    Ok(Checked {
        method,
        path: request.path.clone(),
        body,
    })
}

/// The backend's answer, before the app sees it: never a redirect (it is not followed, and where it points is not
/// the app's to learn), and within the cap.
pub fn check_answer(status: u16, bytes: usize) -> Result<(), String> {
    if (300..400).contains(&status) {
        return Err(format!(
            "the backend answered {status}: a redirect is never followed"
        ));
    }
    if bytes > MOST_ANSWER {
        return Err(format!("the answer is over {MOST_ANSWER} bytes"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(method: &str, path: &str) -> Call {
        Call {
            method: method.into(),
            path: path.into(),
        }
    }

    fn grants() -> Vec<String> {
        vec!["speak".into(), GRANT.into()]
    }

    fn radio() -> Vec<Call> {
        vec![
            call("GET", "/radio-drama/*"),
            call("POST", "/radio-drama/episodes"),
        ]
    }

    fn ask(method: &str, path: &str) -> Request {
        Request {
            method: method.into(),
            path: path.into(),
            body: None,
        }
    }

    fn refused(path: &str) -> bool {
        check_request(&radio(), &ask("GET", path)).is_err()
    }

    #[test]
    fn a_refused_name_with_an_extension_a_dot_or_a_doubled_plural_is_still_refused() {
        for path in [
            "/radio/account.json",
            "/radio/billing.",
            "/radio/users.csv",
            "/radio/userss",
            "/radio/Org",
            "/radio/webhooks",
            "/radio/Settings.json",
        ] {
            assert!(
                check_request(
                    &[Call {
                        method: "GET".into(),
                        path: "/radio/*".into()
                    }],
                    &Request {
                        method: "GET".into(),
                        path: path.into(),
                        body: None
                    }
                )
                .is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn the_fixed_list_is_valid_read_only_and_only_for_a_built_in_app() {
        let fixed: Vec<Call> = FIXED_CALLS.iter().map(|(m, p)| call(m, p)).collect();
        assert_eq!(check(&grants(), &fixed), Ok(()));
        assert_eq!(fixed.len(), 3);
        let id = "0123456789abcdef01234567";
        let ask = |method: &str, path: &str| {
            check_request(
                &fixed,
                &Request {
                    method: method.into(),
                    path: path.into(),
                    body: None,
                },
            )
            .is_ok()
        };
        assert!(ask("GET", "/radio-drama/series"));
        // A series' slug is the server's own word: a refused name there is not refused.
        assert!(ask("GET", "/radio-drama/series/secret"));
        assert!(ask("GET", "/radio-drama/series/team"));
        assert!(ask("GET", "/radio-drama/series/the-lighthouse"));
        assert!(ask("POST", &format!("/radio-drama/episodes/{id}/play")));
        for (method, path) in [
            ("POST", "/radio-drama/series"),
            ("GET", "/radio-drama/series/a/b"),
            ("GET", "/radio-drama/series/"),
            ("DELETE", "/radio-drama/series/x"),
            ("GET", &format!("/radio-drama/episodes/{id}/play")),
            (
                "POST",
                "/radio-drama/episodes/0123456789ABCDEF01234567/play",
            ),
            ("POST", "/radio-drama/episodes/0123456789abcdef0123456/play"),
            (
                "POST",
                "/radio-drama/episodes/0123456789abcdef012345678/play",
            ),
            (
                "POST",
                "/radio-drama/episodes/zzzzzzzzzzzzzzzzzzzzzzzz/play",
            ),
            ("POST", &format!("/radio-drama/episodes/{id}/play/x")),
            ("POST", &format!("/radio-drama/episodes/{id}")),
            ("GET", "/radio-drama/series/{slug}"),
            ("GET", "/radio-drama/series/%2e%2e"),
            ("GET", "/radio-drama/series/account"),
            ("GET", "/radio-drama/other"),
        ] {
            assert!(!ask(method, path), "{method} {path}");
        }
        assert!(BUILT_IN_APPS.iter().all(|app| fixed_for(app) == fixed));
        assert!(fixed_for("some-store-app").is_empty());
        assert!(fixed_for("Radio-Drama").is_empty());
    }

    #[test]
    fn a_plain_list_with_its_grant_passes() {
        assert_eq!(check(&grants(), &radio()), Ok(()));
        assert_eq!(check(&["speak".into()], &[]), Ok(()));
    }

    #[test]
    fn the_grant_and_the_list_go_together() {
        assert!(
            check(&["speak".into()], &radio())
                .unwrap_err()
                .contains("need the account grant")
        );
        assert!(
            check(&grants(), &[])
                .unwrap_err()
                .contains("needs an account list")
        );
    }

    #[test]
    fn a_manifest_refuses_a_bare_wildcard_an_unknown_method_and_repeats() {
        for path in [
            "/*",
            "/",
            "",
            "radio",
            "/radio//x",
            "/radio/",
            "/radio/*/x",
            "/radio/x*",
            "/a/**",
        ] {
            assert!(check(&grants(), &[call("GET", path)]).is_err(), "{path}");
        }
        assert!(check(&grants(), &[call("get", "/a")]).is_err());
        assert!(check(&grants(), &[call("TRACE", "/a")]).is_err());
        assert!(check(&grants(), &[call("GET", "/a"), call("GET", "/a")]).is_err());
        let many: Vec<Call> = (0..=MOST_CALLS)
            .map(|n| call("GET", &format!("/a{n}")))
            .collect();
        assert!(check(&grants(), &many).is_err());
    }

    #[test]
    fn a_manifest_refuses_the_accounts_own_billing_keys_and_other_lamps() {
        for path in [
            "/account/*",
            "/radio/account",
            "/billing/x",
            "/Billing/x",
            "/api-keys/x",
            "/api_keys/x",
            "/keys/*",
            "/tokens/x",
            "/lamps/*",
            "/lamp/x",
            "/users/me",
            "/x/login",
            "/payments/x",
        ] {
            assert!(check(&grants(), &[call("GET", path)]).is_err(), "{path}");
        }
        assert!(check(&grants(), &[call("GET", "/keyboard/layouts")]).is_ok());
    }

    #[test]
    fn a_request_must_be_named_by_method_and_path() {
        assert!(check_request(&radio(), &ask("GET", "/radio-drama/episodes/7")).is_ok());
        assert!(check_request(&radio(), &ask("GET", "/radio-drama/a")).is_ok());
        assert!(check_request(&radio(), &ask("POST", "/radio-drama/episodes")).is_ok());
        for (method, path) in [
            ("POST", "/radio-drama/episodes/7"),
            ("DELETE", "/radio-drama/episodes"),
            ("GET", "/radio-drama"),
            ("GET", "/radio-drama/"),
            ("GET", "/radio-dramas/x"),
            ("GET", "/other/x"),
            ("get", "/radio-drama/x"),
        ] {
            assert!(
                check_request(&radio(), &ask(method, path)).is_err(),
                "{method} {path}"
            );
        }
    }

    #[test]
    fn dot_dot_and_dot_segments_are_refused() {
        for path in [
            "/radio-drama/../account",
            "/radio-drama/./x",
            "/radio-drama/..",
            "/radio-drama/.",
            "/radio-drama/..x/y",
            "/radio-drama/a..b",
            "/../radio-drama/x",
        ] {
            assert!(refused(path), "{path}");
        }
    }

    #[test]
    fn an_encoded_slash_dot_or_double_encoding_is_refused_not_decoded() {
        for path in [
            "/radio-drama/%2e%2e/account",
            "/radio-drama/%2E%2E/account",
            "/radio-drama/..%2faccount",
            "/radio-drama/a%2fb",
            "/radio-drama/a%5cb",
            "/radio-drama/%252e%252e/account",
            "/radio-drama/%252f",
            "/radio-drama/%00",
            "/radio-drama/%",
            "/radio-drama/a%u002fb",
        ] {
            assert!(refused(path), "{path}");
        }
    }

    #[test]
    fn host_tricks_and_url_syntax_are_refused() {
        for path in [
            "//evil.example/radio-drama/x",
            "/radio-drama//x",
            "http://evil.example/radio-drama/x",
            "https://evil.example",
            "radio-drama/x",
            "/radio-drama/x@evil.example",
            "/radio-drama/a:b",
            "/radio-drama/x?token=1",
            "/radio-drama/x#frag",
            "/radio-drama/x;jsessionid=1",
            "/radio-drama\\x",
            "\\\\evil.example\\x",
            "/radio-drama/x y",
            "/radio-drama/\u{ff0f}x",
            "/radio-drama/\u{2215}x",
            "/radio-drama/é",
            "/radio-drama/x\u{0}",
        ] {
            assert!(refused(path), "{path:?}");
        }
    }

    #[test]
    fn a_line_break_cannot_carry_a_header_through_the_path() {
        for path in [
            "/radio-drama/x\r\nAuthorization: Bearer stolen",
            "/radio-drama/x\nHost: evil.example",
            "/radio-drama/x\r\n\r\nGET /account",
            "/radio-drama/x\t",
        ] {
            assert!(refused(path), "{path:?}");
        }
    }

    #[test]
    fn a_request_has_no_headers_and_no_fields_it_does_not_know() {
        let plain: Request =
            serde_json::from_value(json!({"method": "GET", "path": "/radio-drama/x"})).unwrap();
        assert!(plain.body.is_none());
        for extra in [
            json!({"method": "GET", "path": "/radio-drama/x", "headers": {"Authorization": "Bearer x"}}),
            json!({"method": "GET", "path": "/radio-drama/x", "authorization": "x"}),
            json!({"method": "GET", "path": "/radio-drama/x", "host": "evil.example"}),
            json!({"method": "GET", "path": "/radio-drama/x", "url": "https://evil.example"}),
            json!({"method": "GET", "path": "/radio-drama/x", "query": {"a": "b"}}),
            json!({"method": "GET"}),
        ] {
            assert!(
                serde_json::from_value::<Request>(extra.clone()).is_err(),
                "{extra}"
            );
        }
    }

    #[test]
    fn a_body_goes_only_where_the_method_takes_one_and_within_the_cap() {
        let mut post = ask("POST", "/radio-drama/episodes");
        post.body = Some(json!({"title": "one"}));
        let checked = check_request(&radio(), &post).unwrap();
        assert_eq!(checked.method, "POST");
        assert_eq!(checked.body.as_deref(), Some(&br#"{"title":"one"}"#[..]));
        let mut get = ask("GET", "/radio-drama/x");
        get.body = Some(json!({"a": 1}));
        assert!(check_request(&radio(), &get).is_err());
        get.body = Some(Value::Null);
        assert!(check_request(&radio(), &get).is_ok());
        post.body = Some(json!({"text": "x".repeat(MOST_BODY)}));
        assert!(check_request(&radio(), &post).is_err());
    }

    #[test]
    fn a_long_path_is_refused() {
        let long = format!("/radio-drama/{}", "a".repeat(MOST_PATH));
        assert!(refused(&long));
    }

    #[test]
    fn a_redirect_or_a_large_answer_is_never_handed_back() {
        for status in [301, 302, 303, 307, 308] {
            assert!(
                check_answer(status, 10)
                    .unwrap_err()
                    .contains("never followed"),
                "{status}"
            );
        }
        assert!(check_answer(200, MOST_ANSWER).is_ok());
        assert!(check_answer(404, 0).is_ok());
        assert!(check_answer(200, MOST_ANSWER + 1).is_err());
    }
}
