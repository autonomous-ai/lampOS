//! A built-in app's account call, made for its owner with the lamp's key (#10720): the lamp-cloud half. The bus and the
//! app's socket are lamp-control's; this takes an app name, a method and a path and returns the backend's status and
//! body. A bus message is not trusted, so the call is checked here again against the app's fixed list
//! ([`pai_skills::app_account::fixed_for`]); a refused one never reaches the network. The call has no body, goes to the
//! lamp's backend base only, never follows a redirect, takes at most [`WITHIN`] and reads at most
//! [`pai_skills::app_account::MOST_ANSWER`] bytes (more is an error, not a cut). The key and the base are never in an
//! error or a log line.
use crate::beat::{self, WITHIN};
use pai_skills::app_account::{self, Call, Request};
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

/// The URL of `path` on the account's base as stored (`llm_base_url`, with or without its `/api/v1/ai/v1`, `/api/v1/ai` or `/v1`), or
/// `None` without a base.
fn url(base: &str, path: &str) -> Option<String> {
    let base = base.trim().trim_end_matches('/');
    let base = base
        .strip_suffix(API)
        .or_else(|| base.strip_suffix("/api/v1/ai"))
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

/// The most calls in flight at once; `lamp-control` holds four, so more is a request nobody sent.
const MOST_AT_ONCE: usize = 4;
/// How often the request topic is looked at.
const LOOK: Duration = Duration::from_millis(100);

/// What goes back for `request`: the backend's answer, or `why` in one of [`call`]'s fixed phrases.
async fn answered(
    base: &str,
    key: &str,
    request: &pai_msgs::AppAccountRequest,
) -> pai_msgs::AppAccountAnswer {
    let id = request.id.clone();
    let failed = |why: String| pai_msgs::AppAccountAnswer {
        id: id.clone(),
        status: 0,
        body: serde_json::Value::Null,
        why: Some(why),
    };
    match call(base, key, &request.app, &request.method, &request.path).await {
        Err(why) => failed(why),
        Ok(Reply { status, body }) if body.is_empty() => pai_msgs::AppAccountAnswer {
            id,
            status,
            body: serde_json::Value::Null,
            why: None,
        },
        Ok(Reply { body, .. }) if body.len() > pai_msgs::MOST_BODY => {
            failed("the answer is too large".into())
        }
        // A text or HTML answer (a gateway's 502, say) keeps its status; the app is not handed a page it cannot read.
        Ok(Reply { status, body }) => pai_msgs::AppAccountAnswer {
            id,
            status,
            body: serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null),
            why: None,
        },
    }
}

/// Takes `app_account/request`, makes each call with the lamp's `key` on the account's base as it stands then, and
/// answers on `app_account/answer`. Never returns: with no bus, or a topic it cannot take yet, it waits and tries again.
/// A request is not trusted ([`call`] checks it again) and an id and a text field are bounded before use.
pub async fn serve(
    bus: Option<pai_bus::Bus>,
    accounts: tokio::sync::watch::Receiver<Option<crate::account::Account>>,
    key: String,
    said: &mut dyn FnMut(&str),
) {
    let Some(bus) = bus else {
        return std::future::pending().await;
    };
    let mut requests = None;
    let mut out = None;
    let busy = std::sync::Arc::new(tokio::sync::Semaphore::new(MOST_AT_ONCE));
    let (done_tx, mut done_rx) =
        tokio::sync::mpsc::unbounded_channel::<pai_msgs::AppAccountAnswer>();
    let mut told = false;
    loop {
        if requests.is_none() {
            requests = bus
                .subscribe_typed(
                    pai_msgs::AppAccountRequest::TOPIC,
                    "cloud_account",
                    pai_msgs::AppAccountRequest::TYPE,
                )
                .ok();
            out = bus
                .publisher_declared(
                    pai_msgs::AppAccountAnswer::TOPIC,
                    &pai_msgs::AppAccountAnswer::declaration(),
                    crate::lamp::SOURCE,
                )
                .ok();
            if (requests.is_none() || out.is_none()) && !told {
                told = true;
                said("app account calls: the bus topics are not ready yet");
            }
        }
        if let Some(requests) = requests.as_mut() {
            while let Ok(Some(message)) = requests.recv(Duration::ZERO) {
                let Ok(request) = message.parse::<pai_msgs::AppAccountRequest>() else {
                    continue;
                };
                if request.id.is_empty() || request.id.len() > 64 || request.path.len() > 200 {
                    continue;
                }
                let Ok(slot) = busy.clone().try_acquire_owned() else {
                    let _ = done_tx.send(pai_msgs::AppAccountAnswer {
                        id: request.id.clone(),
                        status: 0,
                        body: serde_json::Value::Null,
                        why: Some("the lamp is busy with account calls".into()),
                    });
                    continue;
                };
                let base = accounts
                    .borrow()
                    .as_ref()
                    .map(|account| account.llm_base_url.clone())
                    .unwrap_or_default();
                let key = key.clone();
                let done = done_tx.clone();
                tokio::spawn(async move {
                    let answer = answered(&base, &key, &request).await;
                    drop(slot);
                    let _ = done.send(answer);
                });
            }
        }
        while let Ok(answer) = done_rx.try_recv() {
            if let Some(out) = out.as_mut() {
                let _ = out.publish_json(pai_ipc::monotonic_us(), &answer);
            }
        }
        tokio::time::sleep(LOOK).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_skills::app_account::MOST_ANSWER;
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
            // As a lamp stores it (lamp-75c9, 16 Dec): the base ends in /api/v1/ai, and was doubled.
            "https://api.test/api/v1/ai",
            "https://api.test/api/v1/ai/",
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

    /// The whole cloud half over a real bus: a request for `radio-drama`'s `GET /radio-drama/series` is taken, the
    /// call reaches the fake backend with the key and the app's name, and the answer comes back on the answer topic;
    /// a request for a path outside the fixed list is answered with a reason and never reaches the backend.
    #[tokio::test]
    async fn a_request_on_the_bus_is_called_and_answered_and_a_refused_one_never_leaves() {
        let dir = std::env::temp_dir().join(format!("lampos-acct-serve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bus = pai_bus::Bus::new(&dir).unwrap();
        let (base, seen) = backend(
            ok(r#"{"series":[{"slug":"a","title":"A"}]}"#),
            Duration::ZERO,
        )
        .await;
        let base = base.trim_end_matches("/v1").to_owned();
        let (_tx, accounts) = tokio::sync::watch::channel(Some(crate::account::Account {
            device_id: "d".into(),
            mqtt_endpoint: "b".into(),
            mqtt_port: 1,
            mqtt_username: "u".into(),
            mqtt_password: "p".into(),
            fa_channel: "a".into(),
            fd_channel: "d".into(),
            llm_base_url: base,
        }));
        let mut said = |_: &str| {};
        let server = serve(Some(bus.clone()), accounts, KEY.to_owned(), &mut said);
        let asking = async {
            let mut answers = bus
                .subscribe_typed(
                    pai_msgs::AppAccountAnswer::TOPIC,
                    "test_answers",
                    pai_msgs::AppAccountAnswer::TYPE,
                )
                .unwrap();
            let mut out = bus
                .publisher_declared(
                    pai_msgs::AppAccountRequest::TOPIC,
                    &pai_msgs::AppAccountRequest::declaration(),
                    "test",
                )
                .unwrap();
            tokio::time::sleep(Duration::from_millis(400)).await;
            let mut ask = |id: &str, app: &str, path: &str| {
                out.publish_json(
                    1,
                    &pai_msgs::AppAccountRequest {
                        id: id.into(),
                        app: app.into(),
                        method: "GET".into(),
                        path: path.into(),
                    },
                )
                .unwrap();
            };
            let mut taken = Vec::new();
            ask("one", "radio-drama", "/radio-drama/series");
            ask("two", "radio-drama", "/radio-drama/other");
            ask("three", "some-store-app", "/radio-drama/series");
            for _ in 0..60 {
                while let Ok(Some(message)) = answers.recv(Duration::ZERO) {
                    taken.push(message.parse::<pai_msgs::AppAccountAnswer>().unwrap());
                }
                if taken.len() >= 3 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            taken
        };
        let taken = tokio::select! {
            () = server => unreachable!("serve does not end"),
            taken = asking => taken,
        };
        let by = |id: &str| taken.iter().find(|answer| answer.id == id).unwrap();
        assert_eq!(by("one").status, 200);
        assert_eq!(by("one").body["series"][0]["slug"], "a");
        assert!(by("one").why.is_none());
        assert!(by("two").why.is_some() && by("two").status == 0);
        assert!(by("three").why.is_some());
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1, "only the one named call reached the backend");
        let head = seen[0].to_lowercase();
        assert!(head.starts_with("get /api/v1/ai/v1/radio-drama/series "));
        assert!(
            head.contains("x-lamp-app: radio-drama")
                && head.contains("authorization: bearer voice-key-xyz")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
