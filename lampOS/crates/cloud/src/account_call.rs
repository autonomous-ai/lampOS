//! A built-in app's account call, made for its owner with the lamp's key (#10720): the lamp-cloud half. The bus and the
//! app's socket are lamp-control's; this takes an app name, a method and a path and returns the backend's status and
//! body. A bus message is not trusted, so the call is checked here again against the app's fixed list
//! ([`lamp_skills::app_account::fixed_for`]); a refused one never reaches the network. The call has no body, goes to the
//! lamp's backend base only, never follows a redirect, takes at most [`WITHIN`] and reads at most
//! [`lamp_skills::app_account::MOST_ANSWER`] bytes (more is an error, not a cut). The key and the base are never in an
//! error or a log line.
use crate::beat::{self, WITHIN};
use lamp_skills::app_account::{self, Call, Request};
use std::time::Duration;

/// Where the Autonomous API's calls hang off the backend's base (V1's `…/api/v1/ai/v1`).
const API: &str = "/api/v1/ai/v1";
/// The header that names the app the call is for.
const APP_HEADER: &str = "x-lamp-app";

/// The backend's answer: its status and at most [`MOST_ANSWER`] bytes. A redirect is returned as its status with no body:
/// it is not followed, and where it points is not the app's to learn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

/// The URL of `path` on the account's base as stored (`llm_base_url`, with or without its `/api/v1/ai/v1` or `/v1`), or
/// `None` without a base.
fn url(base: &str, path: &str) -> Option<String> {
    let base = base.trim().trim_end_matches('/');
    let base = base
        .strip_suffix(API)
        .or_else(|| base.strip_suffix("/v1"))
        .unwrap_or(base);
    (!base.is_empty()).then(|| format!("{base}{API}{path}"))
}

/// An app's name as the header takes it: lower-case letters, digits and `-`, at most 47 bytes.
fn name_ok(app: &str) -> bool {
    !app.is_empty()
        && app.len() <= 47
        && app
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `app`'s call `method` `path` on the backend `base` with the lamp's `key`, if the app's fixed list names it.
pub async fn call(
    base: &str,
    key: &str,
    app: &str,
    method: &str,
    path: &str,
) -> Result<Reply, String> {
    call_listed(
        &app_account::fixed_for(app),
        WITHIN,
        base,
        key,
        app,
        method,
        path,
    )
    .await
}

/// [`call`] against a given list: what the tests use, since the fixed list is the lamp's.
async fn call_listed(
    calls: &[Call],
    within: Duration,
    base: &str,
    key: &str,
    app: &str,
    method: &str,
    path: &str,
) -> Result<Reply, String> {
    if !name_ok(app) {
        return Err("the app's name is not one an account call is made for".into());
    }
    let checked = app_account::check_request(
        calls,
        &Request {
            method: method.to_owned(),
            path: path.to_owned(),
            body: None,
        },
    )?;
    let key = key.trim();
    if key.is_empty() || key.chars().any(|c| c.is_control()) {
        return Err("the lamp has no account key".into());
    }
    let url = url(base, &checked.path).ok_or("the lamp has no backend")?;
    let method = reqwest::Method::from_bytes(checked.method.as_bytes())
        .map_err(|_| "the method".to_owned())?;
    let client = beat::client()?;
    let mut response = client
        .request(method, url)
        .timeout(within)
        .header("authorization", format!("Bearer {key}"))
        .header(APP_HEADER, app)
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "no answer in time".to_owned()
            } else {
                "no connection".to_owned()
            }
        })?;
    let status = response.status().as_u16();
    if response.status().is_redirection() {
        return Ok(Reply {
            status,
            body: Vec::new(),
        });
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "the answer broke off".to_owned())?
    {
        body.extend_from_slice(&chunk);
        app_account::check_answer(status, body.len())?;
    }
    Ok(Reply { status, body })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_skills::app_account::MOST_ANSWER;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const KEY: &str = "voice-key-xyz";

    fn listed() -> Vec<Call> {
        vec![
            Call {
                method: "GET".into(),
                path: "/radio-drama/episodes".into(),
            },
            Call {
                method: "POST".into(),
                path: "/radio-drama/plays".into(),
            },
        ]
    }

    /// A backend on a free port that keeps each request's head and body and answers with `reply` (raw, after the
    /// request is read), after `delay`.
    async fn backend(reply: Vec<u8>, delay: Duration) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..n]);
                    if request.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                kept.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request).into_owned());
                tokio::time::sleep(delay).await;
                let _ = socket.write_all(&reply).await;
            }
        });
        (base, seen)
    }

    fn ok(body: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    #[test]
    fn within_is_the_beats_ten_seconds() {
        assert_eq!(WITHIN, Duration::from_secs(10));
    }

    #[test]
    fn the_url_hangs_off_the_base_however_it_is_stored() {
        for base in [
            "https://api.test",
            "https://api.test/",
            "https://api.test/v1",
            "https://api.test/api/v1/ai/v1",
            " https://api.test/api/v1/ai/v1/ ",
        ] {
            assert_eq!(
                url(base, "/radio-drama/episodes").as_deref(),
                Some("https://api.test/api/v1/ai/v1/radio-drama/episodes"),
                "{base}"
            );
        }
        assert_eq!(url("", "/a"), None);
        assert_eq!(url(" / ", "/a"), None);
    }

    #[tokio::test]
    async fn the_server_sees_the_exact_url_and_headers_and_no_body() {
        let (base, seen) = backend(ok("[1,2]"), Duration::ZERO).await;
        let reply = call_listed(
            &listed(),
            WITHIN,
            &base,
            KEY,
            "radio-drama",
            "GET",
            "/radio-drama/episodes",
        )
        .await
        .unwrap();
        assert_eq!(
            reply,
            Reply {
                status: 200,
                body: b"[1,2]".to_vec()
            }
        );
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        let head = seen[0].to_lowercase();
        assert!(
            head.starts_with("get /api/v1/ai/v1/radio-drama/episodes http/1.1\r\n"),
            "{head}"
        );
        assert!(head.contains(&format!("authorization: bearer {KEY}\r\n")));
        assert!(head.contains("x-lamp-app: radio-drama\r\n"));
        assert!(!head.contains("content-length") && !head.contains("content-type"));
        assert!(head.ends_with("\r\n\r\n"), "no body follows the head");
    }

    #[tokio::test]
    async fn a_post_sends_no_body_either() {
        let (base, seen) = backend(ok("{}"), Duration::ZERO).await;
        call_listed(
            &listed(),
            WITHIN,
            &base,
            KEY,
            "radio-drama",
            "POST",
            "/radio-drama/plays",
        )
        .await
        .unwrap();
        let head = seen.lock().unwrap()[0].to_lowercase();
        assert!(head.starts_with("post /api/v1/ai/v1/radio-drama/plays http/1.1"));
        assert!(head.ends_with("\r\n\r\n"));
    }

    #[tokio::test]
    async fn a_redirect_is_returned_as_one_and_never_followed() {
        let (elsewhere, hit) = backend(ok("secret"), Duration::ZERO).await;
        let moved = format!(
            "HTTP/1.1 302 Found\r\nlocation: {elsewhere}/api/v1/ai/v1/radio-drama/episodes\r\ncontent-length: 4\r\nconnection: close\r\n\r\nmove"
        );
        let (base, seen) = backend(moved.into_bytes(), Duration::ZERO).await;
        let reply = call_listed(
            &listed(),
            WITHIN,
            &base,
            KEY,
            "radio-drama",
            "GET",
            "/radio-drama/episodes",
        )
        .await
        .unwrap();
        assert_eq!(reply.status, 302);
        assert!(reply.body.is_empty(), "where it points is not the app's");
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert!(hit.lock().unwrap().is_empty(), "the key went nowhere else");
    }

    #[tokio::test]
    async fn an_answer_over_the_cap_is_an_error_not_a_cut() {
        let big = "x".repeat(MOST_ANSWER + 1);
        let (base, _) = backend(ok(&big), Duration::ZERO).await;
        let error = call_listed(
            &listed(),
            WITHIN,
            &base,
            KEY,
            "radio-drama",
            "GET",
            "/radio-drama/episodes",
        )
        .await
        .unwrap_err();
        assert!(error.contains("over"), "{error}");
        let exact = "y".repeat(MOST_ANSWER);
        let (base, _) = backend(ok(&exact), Duration::ZERO).await;
        let reply = call_listed(
            &listed(),
            WITHIN,
            &base,
            KEY,
            "radio-drama",
            "GET",
            "/radio-drama/episodes",
        )
        .await
        .unwrap();
        assert_eq!(reply.body.len(), MOST_ANSWER);
    }

    #[tokio::test]
    async fn a_slow_server_times_out_and_the_error_has_no_key_or_base() {
        let (base, _) = backend(ok("late"), Duration::from_secs(3)).await;
        let error = call_listed(
            &listed(),
            Duration::from_millis(300),
            &base,
            KEY,
            "radio-drama",
            "GET",
            "/radio-drama/episodes",
        )
        .await
        .unwrap_err();
        assert_eq!(error, "no answer in time");
        assert!(!error.contains(KEY) && !error.contains("127.0.0.1"));
    }

    #[tokio::test]
    async fn a_refused_call_never_reaches_the_server() {
        let (base, seen) = backend(ok("{}"), Duration::ZERO).await;
        let refused: [(&str, &str, &str); 8] = [
            ("radio-drama", "GET", "/radio-drama/other"),
            ("radio-drama", "DELETE", "/radio-drama/episodes"),
            ("radio-drama", "get", "/radio-drama/episodes"),
            ("radio-drama", "GET", "/radio-drama/../account"),
            ("radio-drama", "GET", "/radio-drama/%2e%2e/x"),
            ("radio-drama", "GET", "/account"),
            ("Radio-Drama", "GET", "/radio-drama/episodes"),
            ("", "GET", "/radio-drama/episodes"),
        ];
        for (app, method, path) in refused {
            assert!(
                call_listed(&listed(), WITHIN, &base, KEY, app, method, path)
                    .await
                    .is_err(),
                "{app} {method} {path}"
            );
        }
        // An app that is not built in has no fixed list, and the lamp's list is empty until its paths are agreed.
        assert!(
            call(&base, KEY, "gym-coach", "GET", "/radio-drama/episodes")
                .await
                .is_err()
        );
        assert!(seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn no_key_or_no_backend_is_said_without_either() {
        let (base, seen) = backend(ok("{}"), Duration::ZERO).await;
        for key in ["", "  ", "a\nb"] {
            let error = call_listed(
                &listed(),
                WITHIN,
                &base,
                key,
                "radio-drama",
                "GET",
                "/radio-drama/episodes",
            )
            .await
            .unwrap_err();
            assert_eq!(error, "the lamp has no account key");
        }
        let error = call_listed(
            &listed(),
            WITHIN,
            "",
            KEY,
            "radio-drama",
            "GET",
            "/radio-drama/episodes",
        )
        .await
        .unwrap_err();
        assert!(!error.contains(KEY));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_dead_backend_is_no_connection_and_names_neither_key_nor_base() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        drop(listener);
        let error = call_listed(
            &listed(),
            WITHIN,
            &base,
            KEY,
            "radio-drama",
            "GET",
            "/radio-drama/episodes",
        )
        .await
        .unwrap_err();
        assert_eq!(error, "no connection");
    }
}
