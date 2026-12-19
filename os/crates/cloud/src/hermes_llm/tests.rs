use super::*;
use std::os::unix::fs::PermissionsExt;
use tokio::sync::oneshot;

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const KEY: &str = "relay-key-for-the-test";
const ASKED: &str = r#"{"model":"deepseek-flash","messages":[]}"#;

/// A stand-in relay on loopback: one request, kept whole, answered with
/// `answer` sent in two pieces.
async fn relay(answer: &'static str, kind: &'static str) -> (String, oneshot::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (kept, seen) = oneshot::channel();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 4096];
        let end = loop {
            if let Some(end) = find_head_end(&bytes) {
                break end;
            }
            let read = stream.read(&mut chunk).await.unwrap();
            assert!(read > 0);
            bytes.extend_from_slice(&chunk[..read]);
        };
        let head = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
        let length: usize = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .map(|value| value.trim().parse().unwrap())
            .unwrap_or(0);
        while bytes.len() < end + 4 + length {
            let read = stream.read(&mut chunk).await.unwrap();
            bytes.extend_from_slice(&chunk[..read]);
        }
        let _ = kept.send(bytes);
        let (one, two) = answer.split_at(answer.len() / 2);
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nTransfer-Encoding: chunked\r\n\r\n"
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        for piece in [one, two] {
            let framed = format!("{:x}\r\n{piece}\r\n", piece.len());
            stream.write_all(framed.as_bytes()).await.unwrap();
            stream.flush().await.unwrap();
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        stream.write_all(b"0\r\n\r\n").await.unwrap();
    });
    (format!("http://{address}/api/v1/ai/v1/deepseek"), seen)
}

/// The forwarder on a free loopback port, to `base`.
async fn forwarder(base: &str) -> SocketAddr {
    let listener = Forwarder::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let forwarder = Arc::new(Forwarder::new(base, KEY, TOKEN).unwrap());
    tokio::spawn(forwarder.serve(listener));
    address
}

/// `raw` sent, and the answer's status, head and (de-chunked) body.
async fn ask(address: SocketAddr, raw: &[u8]) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(raw).await.unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).await.unwrap();
    let end = find_head_end(&bytes).expect("an answer's head");
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let status = head[9..12].parse().unwrap();
    let mut body = bytes[end + 4..].to_vec();
    if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        let mut plain = Vec::new();
        let mut rest = &body[..];
        loop {
            let line = find_head_end_line(rest);
            let size =
                usize::from_str_radix(std::str::from_utf8(&rest[..line]).unwrap(), 16).unwrap();
            rest = &rest[line + 2..];
            if size == 0 {
                break;
            }
            plain.extend_from_slice(&rest[..size]);
            rest = &rest[size + 2..];
        }
        body = plain;
    }
    (status, head, body)
}

fn find_head_end_line(bytes: &[u8]) -> usize {
    bytes
        .windows(2)
        .position(|window| window == b"\r\n")
        .unwrap()
}

fn chat(token: Option<&str>, body: &str) -> Vec<u8> {
    let bearer = token
        .map(|token| format!("Authorization: Bearer {token}\r\n"))
        .unwrap_or_default();
    format!(
        "POST {CHAT_PATH} HTTP/1.1\r\nHost: 127.0.0.1\r\n{bearer}\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

#[tokio::test]
async fn it_listens_on_loopback_only_and_answers_only_loopback_peers() {
    let listener = Forwarder::bind(0).await.unwrap();
    assert!(listener.local_addr().unwrap().ip().is_loopback());
    assert_eq!(
        listener.local_addr().unwrap().ip(),
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    );
    assert!(admits("127.0.0.1:5000".parse().unwrap()));
    assert!(admits("[::1]:5000".parse().unwrap()));
    assert!(!admits("192.168.1.20:5000".parse().unwrap()));
    assert!(!admits("0.0.0.0:5000".parse().unwrap()));
}

#[tokio::test]
async fn a_chat_goes_to_the_relay_with_the_key_and_streams_back() {
    let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"rain\"}}]}\n\ndata: [DONE]\n\n";
    let (base, seen) = relay(sse, "text/event-stream").await;
    let address = forwarder(&base).await;
    let body = r#"{"model":"deepseek-flash","stream":true,"messages":[]}"#;
    let (status, head, answer) = ask(address, &chat(Some(TOKEN), body)).await;
    assert_eq!(status, 200);
    assert!(head.contains("Content-Type: text/event-stream"));
    assert_eq!(String::from_utf8(answer).unwrap(), sse);
    let upstream = String::from_utf8(seen.await.unwrap()).unwrap();
    assert!(upstream.starts_with("POST /api/v1/ai/v1/deepseek/chat/completions HTTP/1.1\r\n"));
    let lower = upstream.to_ascii_lowercase();
    assert!(
        lower.contains(&format!("authorization: bearer {KEY}")),
        "the key added"
    );
    assert!(
        !upstream.contains(TOKEN),
        "the local token never leaves the lamp"
    );
    assert!(upstream.ends_with(body), "the body as sent");
}

#[tokio::test]
async fn the_models_list_goes_to_the_relay() {
    let (base, seen) = relay("{\"data\":[]}", "application/json").await;
    let address = forwarder(&base).await;
    let raw = format!("GET {MODELS_PATH} HTTP/1.1\r\nAuthorization: Bearer {TOKEN}\r\n\r\n");
    let (status, _, answer) = ask(address, raw.as_bytes()).await;
    assert_eq!((status, answer.as_slice()), (200, &b"{\"data\":[]}"[..]));
    let upstream = String::from_utf8(seen.await.unwrap()).unwrap();
    assert!(upstream.starts_with("GET /api/v1/ai/v1/deepseek/models HTTP/1.1\r\n"));
}

#[tokio::test]
async fn no_token_or_a_wrong_one_is_refused_and_nothing_reaches_the_relay() {
    let (base, mut seen) = relay("{}", "application/json").await;
    let address = forwarder(&base).await;
    let wrong = "f".repeat(64);
    for token in [None, Some(wrong.as_str()), Some("short")] {
        let (status, _, body) = ask(address, &chat(token, "{}")).await;
        assert_eq!(status, 401, "{token:?}");
        assert!(!String::from_utf8_lossy(&body).contains(KEY));
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(seen.try_recv().is_err(), "the relay was never asked");
}

#[tokio::test]
async fn other_paths_and_methods_are_refused() {
    let address = forwarder("http://127.0.0.1:9/none").await;
    for (raw, want) in [
        (
            format!(
                "POST /v1/deepseek/v1/tools/search HTTP/1.1\r\nAuthorization: Bearer {TOKEN}\r\nContent-Length: 2\r\n\r\n{{}}"
            ),
            404,
        ),
        (
            format!(
                "POST /v1/chat/completions HTTP/1.1\r\nAuthorization: Bearer {TOKEN}\r\nContent-Length: 2\r\n\r\n{{}}"
            ),
            404,
        ),
        (
            format!("GET / HTTP/1.1\r\nAuthorization: Bearer {TOKEN}\r\n\r\n"),
            404,
        ),
        (
            format!("GET {CHAT_PATH} HTTP/1.1\r\nAuthorization: Bearer {TOKEN}\r\n\r\n"),
            405,
        ),
        (
            format!(
                "POST {CHAT_PATH} HTTP/1.1\r\nAuthorization: Bearer {TOKEN}\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"
            ),
            411,
        ),
    ] {
        assert_eq!(ask(address, raw.as_bytes()).await.0, want, "{raw}");
    }
}

/// A refusal's journal line names the forwarder's own method and path,
/// never a search token in the path, a query or a caller's own path.
#[test]
fn a_refusals_journal_line_names_only_the_forwarders_own_path() {
    assert_eq!(asked_name("POST", CHAT_PATH), format!("POST {CHAT_PATH}"));
    assert_eq!(
        asked_name("POST", &format!("{}secret-token/search", search::PREFIX)),
        "POST /v1/search/…"
    );
    assert_eq!(
        asked_name("GET", "/a-callers-own/words"),
        "GET another path"
    );
    assert_eq!(
        asked_name("BREW\u{1b}", CHAT_PATH),
        format!("another method {CHAT_PATH}")
    );
}

#[tokio::test]
async fn a_body_over_the_cap_is_refused_before_it_is_read() {
    let address = forwarder("http://127.0.0.1:9/none").await;
    let raw = format!(
        "POST {CHAT_PATH} HTTP/1.1\r\nAuthorization: Bearer {TOKEN}\r\nContent-Length: {}\r\n\r\n",
        MOST_BODY + 1
    );
    assert_eq!(ask(address, raw.as_bytes()).await.0, 413);
}

#[tokio::test]
async fn an_unreachable_relay_is_a_502_naming_no_key() {
    let address = forwarder("http://127.0.0.1:9/none").await;
    let (status, _, body) = ask(address, &chat(Some(TOKEN), ASKED)).await;
    assert_eq!(status, 502);
    assert!(!String::from_utf8_lossy(&body).contains(KEY));
}

#[test]
fn starts_are_capped_per_minute() {
    let mut started = Started::chat();
    let now = Instant::now();
    for _ in 0..PER_MINUTE {
        assert_eq!(started.take(now), Some(Duration::ZERO));
    }
    assert_eq!(started.take(now), None);
    assert_eq!(
        started.take(now + Duration::from_secs(61)),
        Some(Duration::ZERO)
    );
}

/// #6226: the forwarder starts the listener, which then answers (401
/// without the token).
#[tokio::test]
async fn the_forwarder_starts_the_listener() {
    let dir = tempfile::tempdir().unwrap();
    let (said, mut lines) = tokio::sync::mpsc::unbounded_channel::<String>();
    let mut say = |line: &str| {
        let _ = said.send(line.to_owned());
    };
    // The forwarder never returns: it is driven beside the look, on
    // this task, and dropped with it.
    let serving = serve_when(
        0,
        Some(dir.path()),
        None,
        KEY,
        None,
        std::future::pending(),
        &mut say,
    );
    let look = async {
        let line = tokio::time::timeout(Duration::from_secs(2), lines.recv())
            .await
            .ok()
            .flatten()?;
        let at: SocketAddr = line
            .strip_prefix("the Hermes forwarder listens on ")
            .unwrap_or_else(|| panic!("{line}"))
            .parse()
            .unwrap();
        assert!(at.ip().is_loopback());
        let (status, _, _) = ask(
            at,
            b"GET /v1/deepseek/models HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
        )
        .await;
        Some(status)
    };
    let status = tokio::select! {
        () = serving => unreachable!("the forwarder never returns"),
        status = look => status,
    };
    assert_eq!(status, Some(401));
}

#[test]
fn the_relay_is_the_voices_deepseek() {
    assert_eq!(relay_base(None), COMPANY_DEEPSEEK);
    let product = include_str!("../../../../deploy/product/settings/second.json");
    assert_eq!(relay_base(Some(product)), COMPANY_DEEPSEEK);
    assert_eq!(
        relay_base(Some(
            r#"{"deepseek_base_url":"https://near.invalid/deepseek/"}"#
        )),
        COMPANY_DEEPSEEK,
        "a base on another host is never given the key"
    );
    assert_eq!(
        relay_base(Some(
            r#"{"deepseek_base_url":"https://campaign-api.autonomous.ai.invalid/deepseek"}"#
        )),
        COMPANY_DEEPSEEK
    );
    assert_eq!(
        relay_base(Some(
            r#"{"deepseek_base_url":"https://campaign-api.autonomous.ai/other/deepseek/"}"#
        )),
        "https://campaign-api.autonomous.ai/other/deepseek"
    );
    assert_eq!(
        relay_base(Some(r#"{"llm_base_url":"https://example.invalid/v1"}"#)),
        COMPANY_DEEPSEEK,
        "only the company relay carries the lamp's key"
    );
}

#[test]
fn the_token_is_made_once_private_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let first = token(dir.path()).unwrap();
    assert!(plain(&first) && first.len() == 64);
    let mode = std::fs::metadata(dir.path().join(TOKEN_FILE))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(token(dir.path()).unwrap(), first);
    std::fs::write(dir.path().join(TOKEN_FILE), "bad\n").unwrap();
    let remade = token(dir.path()).unwrap();
    assert!(plain(&remade) && remade != first);
}

#[test]
fn the_debug_line_hides_the_key_and_token() {
    let forwarder = Forwarder::new(COMPANY_DEEPSEEK, KEY, TOKEN).unwrap();
    let shown = format!("{forwarder:?}");
    assert!(!shown.contains(KEY) && !shown.contains(TOKEN));
    assert!(Forwarder::new(COMPANY_DEEPSEEK, "", TOKEN).is_err());
    assert!(Forwarder::new(COMPANY_DEEPSEEK, KEY, "short").is_err());
}

#[tokio::test]
async fn a_chat_for_another_model_or_none_is_refused_before_the_relay() {
    let (base, mut seen) = relay("{}", "application/json").await;
    let address = forwarder(&base).await;
    for body in [
        r#"{"model":"deepseek-v4-pro","messages":[]}"#,
        r#"{"messages":[]}"#,
        r#"{"model":7}"#,
        "not json",
    ] {
        assert_eq!(
            ask(address, &chat(Some(TOKEN), body)).await.0,
            400,
            "{body}"
        );
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(seen.try_recv().is_err(), "the relay was never asked");
}

#[tokio::test]
async fn with_no_place_free_it_is_429_and_no_minute_start_is_used() {
    let listener = Forwarder::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let forwarder = Arc::new(Forwarder::new("http://127.0.0.1:9/none", KEY, TOKEN).unwrap());
    let held = forwarder
        .running
        .clone()
        .acquire_many_owned(AT_ONCE as u32)
        .await
        .unwrap();
    tokio::spawn(forwarder.clone().serve(listener));
    // A body over the cap: refused for want of a place before it is looked at.
    let raw = format!(
        "POST {CHAT_PATH} HTTP/1.1\r\nAuthorization: Bearer {TOKEN}\r\nContent-Length: {}\r\n\r\n",
        MOST_BODY + 1
    );
    assert_eq!(ask(address, raw.as_bytes()).await.0, 429);
    assert!(forwarder.started.lock().unwrap().at.is_empty());
    drop(held);
    assert_eq!(ask(address, &chat(Some(TOKEN), ASKED)).await.0, 502);
    assert_eq!(forwarder.started.lock().unwrap().at.len(), 1);
}

/// One answer of [`metered_relay`]: its status, its `X-Usage-Day-Used` (or
/// none), its `Content-Type` and its body.
type Metered = (u16, Option<&'static str>, &'static str, &'static str);

/// A stand-in relay that answers each of `answers` on a connection of its
/// own, in order, each body sent in two pieces.
async fn metered_relay(answers: Vec<Metered>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        for (status, used, kind, body) in answers {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let mut chunk = [0u8; 4096];
            let end = loop {
                if let Some(end) = find_head_end(&bytes) {
                    break end;
                }
                let read = stream.read(&mut chunk).await.unwrap();
                assert!(read > 0);
                bytes.extend_from_slice(&chunk[..read]);
            };
            let head = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
            let length: usize = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .map(|value| value.trim().parse().unwrap())
                .unwrap_or(0);
            while bytes.len() < end + 4 + length {
                let read = stream.read(&mut chunk).await.unwrap();
                bytes.extend_from_slice(&chunk[..read]);
            }
            let used = used
                .map(|used| format!("X-Usage-Day-Used: {used}\r\n"))
                .unwrap_or_default();
            let head = format!(
                "HTTP/1.1 {status} Answer\r\nContent-Type: {kind}\r\n{used}\
                 Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(head.as_bytes()).await.unwrap();
            let (one, two) = body.split_at(body.len() / 2);
            for piece in [one, two] {
                let framed = format!("{:x}\r\n{piece}\r\n", piece.len());
                stream.write_all(framed.as_bytes()).await.unwrap();
                stream.flush().await.unwrap();
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            stream.write_all(b"0\r\n\r\n").await.unwrap();
        }
    });
    format!("http://{address}/api/v1/ai/v1/deepseek")
}

/// The forwarder on a free loopback port, to `base`, keeping the relay's
/// day in `meter` when given.
async fn metered_forwarder(base: &str, meter: Option<&Path>) -> SocketAddr {
    let listener = Forwarder::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let mut forwarder = Forwarder::new(base, KEY, TOKEN).unwrap();
    if let Some(meter) = meter {
        forwarder = forwarder.with_meter(meter);
    }
    tokio::spawn(Arc::new(forwarder).serve(listener));
    address
}

const STREAMED: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"rain\"}}],\"usage\":null}\n\n\
     data: {\"choices\":[],\"usage\":{\"prompt_tokens\":9000,\"completion_tokens\":120,\
     \"prompt_cache_hit_tokens\":8000}}\n\ndata: [DONE]\n\n";
const WHOLE: &str = r#"{"choices":[],"usage":{"prompt_tokens":100,"completion_tokens":5}}"#;
const LIMIT: &str = r#"{"error":{"code":"usage_limit","message":"day used"}}"#;

/// #7342: with the switch's meter, each answer's day used and each chat's
/// tokens are kept for pai-skills; and every chat is still forwarded as it
/// came, past the voice's share and at the relay's own limit: the forwarder
/// never refuses for it, so the owner's own agent tasks go on.
#[tokio::test]
async fn the_meter_keeps_the_day_used_and_every_chat_still_goes() {
    use pai_skills::relay_share::{self, Reading};
    let dir = tempfile::tempdir().unwrap();
    let base = metered_relay(vec![
        (200, Some("0.412"), "text/event-stream", STREAMED),
        (200, Some("0.990"), "application/json", WHOLE),
        (429, Some("1.000"), "application/json", LIMIT),
        (200, None, "application/json", WHOLE),
    ])
    .await;
    let address = metered_forwarder(&base, Some(dir.path())).await;
    let today = relay_share::day_of(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64,
    );
    let (status, _, answer) = ask(address, &chat(Some(TOKEN), ASKED)).await;
    assert_eq!((status, answer.as_slice()), (200, STREAMED.as_bytes()));
    let kept = relay_share::read(dir.path()).unwrap();
    assert_eq!((kept.day, kept.used, kept.answers), (today, Some(0.412), 1));
    assert_eq!(
        (
            kept.prompt_tokens,
            kept.cached_tokens,
            kept.completion_tokens
        ),
        (9000, 8000, 120)
    );
    // Past any share: forwarded whole all the same.
    let (status, _, answer) = ask(address, &chat(Some(TOKEN), ASKED)).await;
    assert_eq!((status, answer.as_slice()), (200, WHOLE.as_bytes()));
    // The relay's own refusal is the relay's, passed on as it came.
    let (status, _, answer) = ask(address, &chat(Some(TOKEN), ASKED)).await;
    assert_eq!((status, answer.as_slice()), (429, LIMIT.as_bytes()));
    let kept = relay_share::read(dir.path()).unwrap();
    assert_eq!(
        kept,
        Reading {
            day: today,
            used: Some(1.0),
            at_ms: kept.at_ms,
            answers: 3,
            uncounted: 1,
            prompt_tokens: 9100,
            cached_tokens: 8000,
            completion_tokens: 125,
        }
    );
    // A successful answer with no header: no day limit.
    assert_eq!(ask(address, &chat(Some(TOKEN), ASKED)).await.0, 200);
    assert_eq!(relay_share::read(dir.path()).unwrap().used, None);
}

/// Off (no meter): the same answer, byte for byte, and nothing kept.
#[tokio::test]
async fn without_the_meter_nothing_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let base = metered_relay(vec![(200, Some("0.990"), "text/event-stream", STREAMED)]).await;
    let address = metered_forwarder(&base, None).await;
    let (status, _, answer) = ask(address, &chat(Some(TOKEN), ASKED)).await;
    assert_eq!((status, answer.as_slice()), (200, STREAMED.as_bytes()));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// #7342 through both processes' code (#8012, Twelve's, the first builder's
/// and Heron's ask): the relay's `X-Usage-Day-Used` through this forwarder's
/// real meter into `day-used.json`, then pai-skills' bound on a run
/// (`task::would_refuse`, `task::begin`) reading that file, with the share
/// the product's pai-skills unit sets. Under the voice's share a run goes
/// on; at or over it the run is refused, in words the lamp can say; with
/// the header absent it is let through.
#[tokio::test]
async fn the_relays_day_used_through_the_meter_holds_a_skills_run_to_the_voices_share() {
    use pai_skills::{relay_share, task};
    let dir = tempfile::tempdir().unwrap();
    let cloud = dir.path().join("cloud");
    let state = dir.path().join("skills");
    std::fs::create_dir_all(&cloud).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    let base = metered_relay(vec![
        (200, None, "application/json", WHOLE),
        (200, Some("0.400"), "text/event-stream", STREAMED),
        (200, Some("0.500"), "application/json", WHOLE),
        (200, Some("0.800"), "application/json", WHOLE),
        (200, None, "application/json", WHOLE),
    ])
    .await;
    let address = metered_forwarder(&base, Some(&cloud)).await;
    relay_share::set_here(Some(&cloud));
    // One chat through the forwarder, and the bound as pai-skills reads it
    // just after.
    let skills = state.as_path();
    let chat_then_bound = |at: &'static str| async move {
        let (status, _, _) = ask(address, &chat(Some(TOKEN), ASKED)).await;
        assert_eq!(status, 200, "{at}");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        (now, task::would_refuse("gold-price", Some(skills), now))
    };
    let plain = "the lamp has used {used}% of its thinking for today, and the last 50% is kept \
                 for talking, so skills' runs wait until its day starts again";

    // The header absent: not known, so the run is let through.
    let (_, refused) = chat_then_bound("absent").await;
    assert_eq!(relay_share::read(&cloud).unwrap().used, None);
    assert_eq!(refused, None, "no header lets the run through");

    // Under the share: 40% used leaves 60%, so the run goes on, and is
    // counted as it begins.
    let (now_under, refused) = chat_then_bound("under").await;
    assert_eq!(relay_share::read(&cloud).unwrap().used, Some(0.4));
    assert_eq!(refused, None, "under the share the run goes on");
    drop(task::begin("gold-price", Some(&state), now_under).unwrap());
    let counted = std::fs::read(state.join(task::RUNS_FILE)).unwrap();

    // At the share and over it: refused before it is handed over, said
    // plainly, and not counted.
    for (at, used) in [("at", "50"), ("over", "80")] {
        let (now, refused) = chat_then_bound(at).await;
        let refused = refused.unwrap_or_else(|| panic!("{at} the share the run is refused"));
        let told = refused
            .strip_prefix(task::NOT_HANDED)
            .unwrap_or_else(|| panic!("{refused}"));
        assert_eq!(told, plain.replace("{used}", used), "{at}");
        assert_eq!(
            task::begin("gold-price", Some(&state), now).unwrap_err(),
            refused,
            "{at}"
        );
        assert_eq!(
            std::fs::read(state.join(task::RUNS_FILE)).unwrap(),
            counted,
            "{at}"
        );
    }

    // The header absent again, after a day used past the share: let through.
    let (_, refused) = chat_then_bound("absent again").await;
    assert_eq!(relay_share::read(&cloud).unwrap().used, None);
    assert_eq!(refused, None, "no header lets the run through");
    relay_share::set_here(None);
}

#[test]
fn a_streams_usage_is_found_across_its_pieces_and_a_chats_line_is_numbers() {
    let mut usage = Usage::new("text/event-stream");
    for piece in STREAMED.as_bytes().chunks(7) {
        usage.feed(piece);
    }
    let found = usage.end().unwrap();
    assert_eq!(found["prompt_tokens"], 9000);
    assert_eq!(
        told(Some(&found), Some(0.4125)),
        "a chat answer: 9000 prompt tokens (8000 from the cache), 120 completion tokens; \
         the relay's day used 0.412"
    );
    assert_eq!(
        told(None, None),
        "a chat answer: no usage given; the relay's day used not limited"
    );
    let mut whole = Usage::new("application/json");
    whole.feed(WHOLE.as_bytes());
    assert_eq!(whole.end().unwrap()["completion_tokens"], 5);
}

// The person's own model for the agent (#8735).

const OWN_KEY: &str = "own-key-for-the-test";

/// A stand-in endpoint that answers each of `answers` (status, body) on a
/// connection of its own, in order; each request it took, whole, sent on.
async fn endpoint(
    answers: Vec<(u16, &'static str)>,
) -> (String, tokio::sync::mpsc::UnboundedReceiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (took, taken) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        for (status, body) in answers {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let mut chunk = [0u8; 4096];
            let end = loop {
                if let Some(end) = find_head_end(&bytes) {
                    break end;
                }
                let read = stream.read(&mut chunk).await.unwrap();
                assert!(read > 0);
                bytes.extend_from_slice(&chunk[..read]);
            };
            let head = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
            let length: usize = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .map(|value| value.trim().parse().unwrap())
                .unwrap_or(0);
            while bytes.len() < end + 4 + length {
                let read = stream.read(&mut chunk).await.unwrap();
                bytes.extend_from_slice(&chunk[..read]);
            }
            let _ = took.send(String::from_utf8(bytes).unwrap());
            let head = format!(
                "HTTP/1.1 {status} Answer\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(head.as_bytes()).await.unwrap();
        }
    });
    (format!("http://{address}/v1"), taken)
}

/// The person's OpenAI-compatible key handed in as pai-cloud's unit hands
/// it (`own_<file>` in its credentials), at `url` with `model`, its check's
/// second line `tools`.
fn keep_compatible(dir: &Path, url: &str, model: &str, tools: &str) {
    for (name, text) in [
        ("openai_compatible.key", OWN_KEY),
        ("openai_compatible.url", url),
        ("openai_compatible.model", model),
        ("openai_compatible.checked", &format!("works\n{tools}")),
    ] {
        std::fs::write(dir.join(format!("own_{name}")), text).unwrap();
    }
}

/// Every credential the unit hands in, as its blank fallback (`\n`): a
/// lamp with no key of the person's.
fn blank(dir: &Path) {
    for name in handed_in() {
        std::fs::write(dir.join(format!("own_{name}")), "\n").unwrap();
        std::fs::write(dir.join(format!("{AGENTS_PREFIX}{name}")), "\n").unwrap();
        for engine in own_model::ENGINES {
            std::fs::write(dir.join(format!("{ENGINE_PREFIX}{engine}_{name}")), "\n").unwrap();
        }
    }
}

const AGENTS_KEY: &str = "agents-own-key-for-the-test";

/// #10758: with the reasoning agents' own model set, an agent's chat goes
/// to it with the agents' key, and a think-fast one (the lamp's own judge)
/// keeps the fast brain's route; with none set, both share the fast brain's.
/// Neither key is ever in a journal line (the route's `told`).
#[tokio::test]
async fn an_agents_own_model_takes_the_agents_chat_and_think_fast_keeps_the_fast_route() {
    let own = tempfile::tempdir().unwrap();
    let (fast_url, mut fast_asked) = endpoint(vec![(200, WHOLE), (200, WHOLE), (200, WHOLE)]).await;
    let (agents_url, mut agents_asked) = endpoint(vec![(200, WHOLE)]).await;
    blank(own.path());
    keep_compatible(own.path(), &fast_url, "fast-model-1", "tools");
    for (name, text) in [
        ("openai_compatible.key", AGENTS_KEY),
        ("openai_compatible.url", agents_url.as_str()),
        ("openai_compatible.model", "agents-model-1"),
        ("openai_compatible.checked", "works\ntools"),
    ] {
        std::fs::write(own.path().join(format!("{AGENTS_PREFIX}{name}")), text).unwrap();
    }
    let keys = OwnKeys::credentials(own.path());
    let agents = keys.agents().route().unwrap();
    assert_eq!(agents.name, "agents-model-1");
    assert!(!agents.told().contains(AGENTS_KEY), "{}", agents.told());

    let listener = Forwarder::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let forwarder = Forwarder::new("http://127.0.0.1:9/v1", KEY, TOKEN)
        .unwrap()
        .with_own(&keys);
    tokio::spawn(Arc::new(forwarder).serve(listener));
    let body = r#"{"model":"deepseek-flash","stream":false,"messages":[],"tools":[]}"#;
    let (status, _, _) = ask(address, &chat(Some(TOKEN), body)).await;
    assert_eq!(status, 200);
    let upstream = agents_asked.recv().await.unwrap();
    assert!(
        upstream.contains(r#""model":"agents-model-1""#),
        "{upstream}"
    );
    let lower = upstream.to_ascii_lowercase();
    assert!(lower.contains(&format!("authorization: bearer {AGENTS_KEY}")));
    let (status, _, _) = ask(address, &fast_chat(body)).await;
    assert_eq!(status, 200);
    let upstream = fast_asked.recv().await.unwrap();
    assert!(upstream.contains(r#""model":"fast-model-1""#), "{upstream}");
    assert!(
        upstream
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {OWN_KEY}"))
    );

    // None set (the blank fallbacks): the agents share the fast brain's.
    blank(own.path());
    keep_compatible(own.path(), &fast_url, "fast-model-1", "tools");
    let listener = Forwarder::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let forwarder = Forwarder::new("http://127.0.0.1:9/v1", KEY, TOKEN)
        .unwrap()
        .with_own(&keys);
    assert!(forwarder.agents.is_none());
    tokio::spawn(Arc::new(forwarder).serve(listener));
    for raw in [chat(Some(TOKEN), body), fast_chat(body)] {
        let (status, _, _) = ask(address, &raw).await;
        assert_eq!(status, 200);
        assert!(
            fast_asked
                .recv()
                .await
                .unwrap()
                .contains(r#""model":"fast-model-1""#)
        );
    }
}

/// #10758, behaviour-neutral until the app sets one: with no agents' model
/// (every `own_agents_<file>` its blank fallback, a lamp after setup), every
/// chat routes exactly as before: no key of the person's, the relay, agent
/// and think-fast alike; and the route read is today's.
#[tokio::test]
async fn with_no_agents_model_every_chat_routes_as_before() {
    let own = tempfile::tempdir().unwrap();
    blank(own.path());
    let keys = OwnKeys::credentials(own.path());
    assert_eq!(
        keys.agents().route().err().unwrap(),
        "no model key of the person's"
    );
    let forwarder = Forwarder::new("http://127.0.0.1:9/v1", KEY, TOKEN)
        .unwrap()
        .with_own(&keys);
    assert!(forwarder.own.is_none() && forwarder.agents.is_none());
    assert!(forwarder.route(false, None).is_none() && forwarder.route(true, None).is_none());
    let (relay_base, mut relayed) = endpoint(vec![(200, WHOLE), (200, WHOLE), (200, WHOLE)]).await;
    let listener = Forwarder::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    // Each engine's token too (#10758 part 2): with no engine's model set,
    // a chat on one routes exactly as on Hermes' token.
    let forwarder = Forwarder::new(&relay_base, KEY, TOKEN)
        .unwrap()
        .with_own(&keys)
        .with_engine_tokens(vec![("codex", CODEX_TOKEN.to_owned())]);
    assert!(forwarder.engines.is_empty());
    assert!(forwarder.route(false, Some("codex")).is_none());
    tokio::spawn(Arc::new(forwarder).serve(listener));
    let body = r#"{"model":"deepseek-flash","stream":false,"messages":[],"tools":[]}"#;
    for raw in [
        chat(Some(TOKEN), body),
        fast_chat(body),
        chat(Some(CODEX_TOKEN), body),
    ] {
        let (status, _, _) = ask(address, &raw).await;
        assert_eq!(status, 200);
        let upstream = relayed.recv().await.unwrap().to_ascii_lowercase();
        assert!(
            upstream.contains(&format!("authorization: bearer {KEY}")),
            "{upstream}"
        );
    }
}

const CODEX_TOKEN: &str = "c0dec0dec0dec0dec0dec0dec0dec0dec0dec0dec0dec0dec0dec0dec0dec0de";
const CLAUDE_TOKEN: &str = "c1a0dec1a0dec1a0dec1a0dec1a0dec1a0dec1a0dec1a0dec1a0dec1a0dec1a0";
const CODEX_KEY: &str = "codex-own-key-for-the-test";

/// An OpenAI-compatible model handed in under `prefix`, as pai-cloud's unit
/// hands one in, its check's second line `tools`.
fn keep_as(dir: &Path, prefix: &str, key: &str, url: &str, model: &str) {
    for (name, text) in [
        ("openai_compatible.key", key),
        ("openai_compatible.url", url),
        ("openai_compatible.model", model),
        ("openai_compatible.checked", "works\ntools"),
    ] {
        std::fs::write(dir.join(format!("{prefix}{name}")), text).unwrap();
    }
}

/// #10758 part 2: a chat on an engine's own token goes to that engine's
/// own model; an engine with none falls to the agents' own, then the fast
/// brain's, then the relay; Hermes' shared token takes the agents' route as
/// before; a think-fast chat keeps the fast route whatever token it holds;
/// a token none of these is refused. No key in a journal line.
#[tokio::test]
async fn an_engines_token_takes_its_own_model_else_the_agents_then_the_fast_brains() {
    let own = tempfile::tempdir().unwrap();
    let (fast_url, mut fast_asked) = endpoint(vec![(200, WHOLE), (200, WHOLE)]).await;
    let (agents_url, mut agents_asked) = endpoint(vec![(200, WHOLE), (200, WHOLE)]).await;
    let (codex_url, mut codex_asked) = endpoint(vec![(200, WHOLE)]).await;
    blank(own.path());
    keep_compatible(own.path(), &fast_url, "fast-model-1", "tools");
    keep_as(
        own.path(),
        AGENTS_PREFIX,
        AGENTS_KEY,
        &agents_url,
        "agents-model-1",
    );
    let codex = format!("{ENGINE_PREFIX}codex_");
    keep_as(own.path(), &codex, CODEX_KEY, &codex_url, "codex-model-1");
    let keys = OwnKeys::credentials(own.path());
    let route = keys.level("codex").route().unwrap();
    assert!(route.whose().contains("codex") && !route.told().contains(CODEX_KEY));

    let listener = Forwarder::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let forwarder = Forwarder::new("http://127.0.0.1:9/v1", KEY, TOKEN)
        .unwrap()
        .with_own(&keys)
        .with_engine_tokens(vec![
            ("codex", CODEX_TOKEN.to_owned()),
            ("claude", CLAUDE_TOKEN.to_owned()),
        ]);
    tokio::spawn(Arc::new(forwarder).serve(listener));
    let body = r#"{"model":"deepseek-flash","stream":false,"messages":[],"tools":[]}"#;
    let (status, _, _) = ask(address, &chat(Some(CODEX_TOKEN), body)).await;
    assert_eq!(status, 200);
    let upstream = codex_asked.recv().await.unwrap();
    assert!(
        upstream.contains(r#""model":"codex-model-1""#),
        "{upstream}"
    );
    assert!(
        upstream
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {CODEX_KEY}"))
    );
    // Claude Code has no model of its own, and Hermes' token names no
    // engine: both the agents' own.
    for token in [CLAUDE_TOKEN, TOKEN] {
        let (status, _, _) = ask(address, &chat(Some(token), body)).await;
        assert_eq!(status, 200);
        let upstream = agents_asked.recv().await.unwrap();
        assert!(
            upstream.contains(r#""model":"agents-model-1""#),
            "{upstream}"
        );
    }
    // Think-fast on the engine's token: the fast brain's.
    let raw = String::from_utf8(chat(Some(CODEX_TOKEN), body)).unwrap();
    let fast = raw.replacen("\r\n", "\r\nx-lamp-think-fast: 1\r\n", 1);
    let (status, _, _) = ask(address, fast.as_bytes()).await;
    assert_eq!(status, 200);
    assert!(
        fast_asked
            .recv()
            .await
            .unwrap()
            .contains(r#""model":"fast-model-1""#)
    );
    let wrong = "0".repeat(64);
    let (status, _, _) = ask(address, &chat(Some(&wrong), body)).await;
    assert_eq!(status, 401);

    // No agents' model: the engine without one falls to the fast brain's.
    blank(own.path());
    keep_compatible(own.path(), &fast_url, "fast-model-1", "tools");
    let forwarder = Forwarder::new("http://127.0.0.1:9/v1", KEY, TOKEN)
        .unwrap()
        .with_own(&keys)
        .with_engine_tokens(vec![("claude", CLAUDE_TOKEN.to_owned())]);
    let listener = Forwarder::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(Arc::new(forwarder).serve(listener));
    let (status, _, _) = ask(address, &chat(Some(CLAUDE_TOKEN), body)).await;
    assert_eq!(status, 200);
    assert!(
        fast_asked
            .recv()
            .await
            .unwrap()
            .contains(r#""model":"fast-model-1""#)
    );
}

/// #10758 part 2: each engine's token is made once, 0600, beside Hermes'
/// and kept across starts; each is unlike Hermes', the search's and every
/// other engine's; one made equal to another is made anew.
#[test]
fn each_engines_token_is_made_private_distinct_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let tokens = engine_tokens(dir.path()).unwrap();
    assert_eq!(
        tokens.iter().map(|(engine, _)| *engine).collect::<Vec<_>>(),
        own_model::ENGINES
    );
    let mut all: Vec<String> = tokens.iter().map(|(_, token)| token.clone()).collect();
    all.push(token(dir.path()).unwrap());
    all.push(search_token(dir.path()).unwrap());
    let mut distinct = all.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), all.len());
    for engine in own_model::ENGINES {
        let mode = std::fs::metadata(dir.path().join(format!("{ENGINE_TOKEN_PREFIX}{engine}")))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert_eq!(engine_tokens(dir.path()).unwrap(), tokens);
    // Codex's made equal to Hermes': made anew, the others kept.
    std::fs::write(
        dir.path().join(format!("{ENGINE_TOKEN_PREFIX}codex")),
        format!("{}\n", token(dir.path()).unwrap()),
    )
    .unwrap();
    let again = engine_tokens(dir.path()).unwrap();
    assert!(again[0].1 != token(dir.path()).unwrap() && plain(&again[0].1));
    assert_eq!(again[1..], tokens[1..]);
}

/// The forwarder to the relay at `base`, with the person's keys in `own`
/// and the relay's day in `meter` when given.
async fn own_forwarder(base: &str, own: &Path, meter: Option<&Path>) -> SocketAddr {
    let listener = Forwarder::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let mut forwarder = Forwarder::new(base, KEY, TOKEN)
        .unwrap()
        .with_own(&OwnKeys::credentials(own));
    if let Some(meter) = meter {
        forwarder = forwarder.with_meter(meter);
    }
    tokio::spawn(Arc::new(forwarder).serve(listener));
    address
}

fn models() -> Vec<u8> {
    format!("GET {MODELS_PATH} HTTP/1.1\r\nAuthorization: Bearer {TOKEN}\r\n\r\n").into_bytes()
}

/// The agent's chat goes to the person's model with their key, `model`
/// made theirs and the rest as sent, and `/models` is answered here; the
/// relay's day is not counted. Removed, the helper restarts pai-cloud with
/// the blank credentials: the relay.
#[tokio::test]
async fn an_own_model_takes_the_agents_chat_and_a_removed_one_gives_it_back() {
    let own = tempfile::tempdir().unwrap();
    let meter = tempfile::tempdir().unwrap();
    let (url, mut asked) = endpoint(vec![(200, WHOLE)]).await;
    let (relay_base, mut relayed) = endpoint(vec![(200, WHOLE)]).await;
    blank(own.path());
    keep_compatible(own.path(), &url, "their-model-1", "tools");
    let address = own_forwarder(&relay_base, own.path(), Some(meter.path())).await;
    let body = r#"{"model":"deepseek-flash","stream":false,"messages":[],"tools":[]}"#;
    let (status, _, answer) = ask(address, &chat(Some(TOKEN), body)).await;
    assert_eq!((status, answer.as_slice()), (200, WHOLE.as_bytes()));
    let upstream = asked.recv().await.unwrap();
    assert!(upstream.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    let lower = upstream.to_ascii_lowercase();
    assert!(lower.contains(&format!("authorization: bearer {OWN_KEY}")));
    assert!(!upstream.contains(KEY) && !upstream.contains(TOKEN));
    let sent: Value = serde_json::from_str(upstream.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(sent["model"], "their-model-1");
    assert_eq!(
        (sent["stream"].clone(), sent["tools"].clone()),
        (Value::Bool(false), serde_json::json!([]))
    );
    let (status, _, listed) = ask(address, &models()).await;
    assert_eq!(status, 200);
    let listed: Value = serde_json::from_slice(&listed).unwrap();
    assert_eq!(listed["data"][0]["id"], MODEL);
    assert!(
        pai_skills::relay_share::read(meter.path()).is_none(),
        "the person's own spend is not the relay's day"
    );
    assert!(relayed.try_recv().is_err(), "the relay was never asked");
    // Removed: pai-cloud started again with the blank fallbacks.
    blank(own.path());
    let address = own_forwarder(&relay_base, own.path(), None).await;
    let (status, _, _) = ask(address, &chat(Some(TOKEN), ASKED)).await;
    assert_eq!(status, 200);
    let upstream = relayed.recv().await.unwrap();
    assert!(
        upstream
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {KEY}"))
    );
    assert!(
        upstream.ends_with(ASKED),
        "the relay's chat as the agent sent it"
    );
}

/// A key that fails at the person's endpoint (401) sends that chat to the
/// relay, as the agent sent it.
#[tokio::test]
async fn an_own_401_falls_back_to_the_relay() {
    let own = tempfile::tempdir().unwrap();
    let (url, mut asked) = endpoint(vec![(401, r#"{"error":"bad key"}"#)]).await;
    let (relay_base, mut relayed) = endpoint(vec![(200, WHOLE)]).await;
    keep_compatible(own.path(), &url, "their-model-1", "tools");
    let address = own_forwarder(&relay_base, own.path(), None).await;
    let (status, _, answer) = ask(address, &chat(Some(TOKEN), ASKED)).await;
    assert_eq!((status, answer.as_slice()), (200, WHOLE.as_bytes()));
    assert!(
        asked.recv().await.is_some(),
        "the person's model was asked first"
    );
    let upstream = relayed.recv().await.unwrap();
    assert!(
        upstream
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {KEY}"))
    );
    assert!(upstream.ends_with(ASKED));
}

/// A forged model is still refused with an own route, before anything is
/// asked.
#[tokio::test]
async fn a_forged_model_is_still_a_400_on_the_own_route() {
    let own = tempfile::tempdir().unwrap();
    let (url, mut asked) = endpoint(vec![(200, WHOLE)]).await;
    keep_compatible(own.path(), &url, "their-model-1", "tools");
    let address = own_forwarder("http://127.0.0.1:9/none", own.path(), None).await;
    let forged = r#"{"model":"their-model-1","messages":[]}"#;
    assert_eq!(ask(address, &chat(Some(TOKEN), forged)).await.0, 400);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(asked.try_recv().is_err());
}

/// The route from the credentials: the voice's precedence; blank
/// fallbacks, hearing and voice keys alone, or a failed or missing tool
/// check: the relay.
#[test]
fn the_route_is_the_voices_model_and_only_with_its_tool_check() {
    let own = tempfile::tempdir().unwrap();
    let keys = OwnKeys::credentials(own.path());
    blank(own.path());
    assert_eq!(keys.route().err().unwrap(), "no model key of the person's");
    let write = |name: &str, text: &str| {
        std::fs::write(own.path().join(format!("own_{name}")), text).unwrap()
    };
    // Never handed in, but the relay even if they were.
    write("deepgram.key", "dg");
    write("elevenlabs.key", "el");
    assert_eq!(keys.route().err().unwrap(), "no model key of the person's");
    write("deepseek.key", "ds");
    write("deepseek.checked", "works");
    assert!(
        keys.route().err().unwrap().contains("no tool call"),
        "kept before the check"
    );
    write("deepseek.checked", "works\ntools");
    assert_eq!(
        keys.route().unwrap().told(),
        "own deepseek deepseek-flash at api.deepseek.com"
    );
    // OpenRouter over DeepSeek; its tool check failed: the relay, not DeepSeek.
    write("openrouter.key", "or");
    write("openrouter.model", "google/gemini-3.6-flash");
    write("openrouter.checked", "works\nno_tools");
    assert!(
        keys.route()
            .err()
            .unwrap()
            .contains("openrouter model made no tool call")
    );
    write("openrouter.checked", "works\ntools");
    assert_eq!(
        keys.route().unwrap().told(),
        "own openrouter google/gemini-3.6-flash at openrouter.ai"
    );
    write("openrouter.key", "\n");
    write("gemini.key", "gm");
    write("gemini.model", "gemini-3.6-flash");
    write("gemini.checked", "works\ntools");
    let route = keys.route().unwrap();
    assert_eq!(route.chat_base, own_model::GEMINI_OPENAI_API);
    // An endpoint not https is never given the key.
    write("openai_compatible.key", "oc");
    write("openai_compatible.url", "http://models.example.com/v1");
    write("openai_compatible.model", "m");
    write("openai_compatible.checked", "works\ntools");
    assert!(
        keys.route()
            .err()
            .unwrap()
            .contains("openai_compatible URL")
    );
}

/// The product unit hands in each model service's files and nothing else
/// of the person's folder, each with a blank fallback first, so a lamp with
/// no key of the person's still starts pai-cloud: systemd 252 fails a
/// unit whose `LoadCredential=` file is missing unless a `SetCredential=`
/// of the same name gives the fallback (pai-skills' `owner`, lamp-75c9, 5
/// Nov), and an empty one fails too, so it is one newline.
#[test]
fn the_unit_hands_in_only_the_model_keys_each_with_a_blank_fallback() {
    assert_eq!(OWN_FOLDER, pai_setup::keys::FOLDER);
    let unit = include_str!("../../../../deploy/product/pai-cloud.service");
    let lines: Vec<&str> = unit.lines().collect();
    let (mut loaded, mut agents, mut engines) = (Vec::new(), Vec::new(), Vec::new());
    for (at, line) in lines.iter().enumerate() {
        let Some(load) = line.strip_prefix("LoadCredential=own") else {
            continue;
        };
        let (name, from) = load.split_once(':').unwrap();
        // The reasoning agents' own model (#10758): the same files from
        // the keys helper's agents folder beside `own/`, as `own_agents_<file>`.
        if let Some(file) = name.strip_prefix(&AGENTS_PREFIX[3..]) {
            assert_eq!(from, format!("{AGENTS_FOLDER}/{file}"));
            assert!(
                lines[..at].contains(&format!("SetCredential={AGENTS_PREFIX}{file}:\\n").as_str()),
                "{file}'s blank fallback first"
            );
            agents.push(file.to_owned());
            continue;
        }
        // Each engine's own model (#10758 part 2): the same files from its
        // folder under the agents', as `own_engine_<engine>_<file>`.
        if let Some(rest) = name.strip_prefix(&ENGINE_PREFIX[3..]) {
            let (engine, file) = rest.split_once('_').unwrap();
            assert_eq!(from, format!("{AGENTS_FOLDER}/{engine}/{file}"));
            assert!(
                lines[..at].contains(&format!("SetCredential={ENGINE_PREFIX}{rest}:\\n").as_str()),
                "{rest}'s blank fallback first"
            );
            engines.push((engine.to_owned(), file.to_owned()));
            continue;
        }
        let file = name
            .strip_prefix('_')
            .expect("own_<file>, never the folder");
        assert_eq!(from, format!("{OWN_FOLDER}/{file}"));
        assert!(
            lines[..at].contains(&format!("SetCredential=own_{file}:\\n").as_str()),
            "{file}'s blank fallback first"
        );
        loaded.push(file.to_owned());
    }
    assert_eq!(loaded, handed_in());
    assert_eq!(agents, handed_in());
    let every: Vec<(String, String)> = own_model::ENGINES
        .into_iter()
        .flat_map(|engine| {
            handed_in()
                .into_iter()
                .map(move |file| (engine.to_owned(), file))
        })
        .collect();
    assert_eq!(engines, every);
    assert_eq!(AGENTS_FOLDER, pai_setup::keys::AGENTS_FOLDER);
    assert!(
        !loaded
            .iter()
            .any(|file| file.starts_with("deepgram") || file.starts_with("elevenlabs"))
    );
    assert!(!unit.contains(&format!("ReadOnlyPaths=-{OWN_FOLDER}")));
}

/// A stand-in relay that streams one chat answer in two pieces, `gap`
/// apart.
async fn slow_relay(gap: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 4096];
        while !String::from_utf8_lossy(&bytes).ends_with(ASKED) {
            let read = stream.read(&mut chunk).await.unwrap();
            assert!(read > 0);
            bytes.extend_from_slice(&chunk[..read]);
        }
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                    Transfer-Encoding: chunked\r\n\r\n";
        stream.write_all(head.as_bytes()).await.unwrap();
        for piece in ["data: {\"a\":1}\n\n", "data: [DONE]\n\n"] {
            let framed = format!("{:x}\r\n{piece}\r\n", piece.len());
            stream.write_all(framed.as_bytes()).await.unwrap();
            stream.flush().await.unwrap();
            tokio::time::sleep(gap).await;
        }
        let _ = stream.write_all(b"0\r\n\r\n").await;
    });
    format!("http://{address}/v1")
}

/// A stop while `gap` holds a streamed chat, drained `within`: the chat's
/// answer as the agent saw it, and the forwarder's lines.
async fn stopped_during_a_chat(gap: Duration, within: Duration) -> (Vec<u8>, Vec<String>) {
    let base = slow_relay(gap).await;
    let listener = Forwarder::bind(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let forwarder = Arc::new(Forwarder::new(&base, KEY, TOKEN).unwrap());
    let (stop, stopped) = oneshot::channel::<()>();
    let serving = tokio::spawn(forwarder.clone().serve_until(
        listener,
        async {
            let _ = stopped.await;
        },
        within,
    ));
    let asking = tokio::spawn(async move {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(&chat(Some(TOKEN), ASKED)).await.unwrap();
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes).await;
        bytes
    });
    while forwarder.flights.lock().unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    stop.send(()).unwrap();
    let cut = serving.await.unwrap();
    // A new chat once the stop began is refused, never half-answered.
    assert!(forwarder.take_off().is_none());
    drop(forwarder);
    let answer = tokio::time::timeout(Duration::from_secs(5), asking)
        .await
        .map(Result::unwrap)
        .unwrap_or_default();
    (answer, cut)
}

/// #8735: pai-cloud's stop (the keys helper's restart) lets a streamed
/// chat in flight end within the drain, its answer whole.
#[tokio::test]
async fn a_stop_drains_a_chat_in_flight() {
    let (answer, cut) =
        stopped_during_a_chat(Duration::from_millis(100), Duration::from_secs(5)).await;
    assert_eq!(
        cut,
        [
            "the Hermes forwarder: stopped, 1 chats in flight ended, 0 cut; \
          a chat sent before pai-cloud is back is refused"
        ]
    );
    let answer = String::from_utf8_lossy(&answer);
    assert!(
        answer.contains("[DONE]") && answer.ends_with("0\r\n\r\n"),
        "{answer}"
    );
}

/// #8735: a chat past the drain's bound is cut, said with how long it had
/// run.
#[tokio::test]
async fn a_chat_past_the_drain_is_cut_and_said() {
    let (_, cut) = stopped_during_a_chat(Duration::from_secs(3), Duration::from_millis(200)).await;
    assert_eq!(cut.len(), 2, "{cut:?}");
    assert!(
        cut[0].contains("0 chats in flight ended, 1 cut"),
        "{}",
        cut[0]
    );
    assert!(
        cut[1].starts_with("the Hermes forwarder: a chat in flight was cut by a stop (")
            && cut[1].ends_with(" ms in)"),
        "{}",
        cut[1]
    );
}

fn fast_chat(body: &str) -> Vec<u8> {
    let raw = String::from_utf8(chat(Some(TOKEN), body)).unwrap();
    raw.replacen("\r\n", "\r\nx-lamp-think-fast: 1\r\n", 1)
        .into_bytes()
}

#[test]
fn fast_thinking_recognizes_only_deepseek_routes() {
    for (model, base, name, expected) in [
        (Model::DeepSeek, "https://custom.example/v1", "custom", true),
        (
            Model::OpenAiCompatible,
            "https://custom.example/v1",
            "DeepSeek-flash",
            true,
        ),
        (
            Model::OpenAiCompatible,
            "https://api.deepseek.com/v1",
            "custom",
            true,
        ),
        (Model::OpenAiCompatible, COMPANY_DEEPSEEK, "custom", true),
        (
            Model::OpenAiCompatible,
            "https://api.deepseek.com.example/v1",
            "custom",
            false,
        ),
        (
            Model::OpenAiCompatible,
            "https://custom.example/v1",
            "their-model",
            false,
        ),
    ] {
        let route = OwnRoute {
            model,
            chat_base: base.into(),
            name: name.into(),
            key: OWN_KEY.into(),
            level: None,
        };
        assert_eq!(route.is_deepseek(COMPANY_DEEPSEEK), expected);
    }
}

#[tokio::test]
async fn fast_intent_disables_relay_thinking_and_stays_a_local_header() {
    let (base, mut seen) = endpoint(vec![(200, WHOLE), (200, WHOLE)]).await;
    let address = forwarder(&base).await;
    for fast in [false, true] {
        let raw = if fast {
            fast_chat(ASKED)
        } else {
            chat(Some(TOKEN), ASKED)
        };
        assert_eq!(ask(address, &raw).await.0, 200);
        let sent = seen.recv().await.unwrap();
        let (head, body) = sent.split_once("\r\n\r\n").unwrap();
        assert!(!head.to_ascii_lowercase().contains("x-lamp-think-fast"));
        let mut expected: Value = serde_json::from_str(ASKED).unwrap();
        if fast {
            expected["thinking"] = serde_json::json!({"type":"disabled"});
        }
        assert_eq!(serde_json::from_str::<Value>(body).unwrap(), expected);
        if !fast {
            assert_eq!(body, ASKED, "ordinary agent body unchanged");
        }
    }
}

#[tokio::test]
async fn fast_intent_respects_own_routes_and_reapplies_on_auth_fallback() {
    for (name, fast, status) in [
        ("their-model-1", false, 200),
        ("deepseek-flash", false, 200),
        ("their-model-1", true, 200),
        ("deepseek-flash", true, 200),
        ("their-model-1", true, 401),
    ] {
        let own = tempfile::tempdir().unwrap();
        let (url, mut asked) = endpoint(vec![(status, WHOLE)]).await;
        let (relay_base, mut relayed) = endpoint(vec![(200, WHOLE)]).await;
        keep_compatible(own.path(), &url, name, "tools");
        let address = own_forwarder(&relay_base, own.path(), None).await;
        let raw = if fast {
            fast_chat(ASKED)
        } else {
            chat(Some(TOKEN), ASKED)
        };
        assert_eq!(ask(address, &raw).await.0, 200);
        let upstream = asked.recv().await.unwrap();
        let (head, body) = upstream.split_once("\r\n\r\n").unwrap();
        assert!(!head.to_ascii_lowercase().contains("x-lamp-think-fast"));
        let mut expected: Value = serde_json::from_str(ASKED).unwrap();
        expected["model"] = name.into();
        if fast && name.starts_with("deepseek") {
            expected["thinking"] = serde_json::json!({"type":"disabled"});
        }
        assert_eq!(serde_json::from_str::<Value>(body).unwrap(), expected);
        if status == 401 {
            let sent = relayed.recv().await.unwrap();
            let (head, body) = sent.split_once("\r\n\r\n").unwrap();
            assert!(!head.to_ascii_lowercase().contains("x-lamp-think-fast"));
            let mut expected: Value = serde_json::from_str(ASKED).unwrap();
            expected["thinking"] = serde_json::json!({"type":"disabled"});
            assert_eq!(serde_json::from_str::<Value>(body).unwrap(), expected);
        } else {
            assert!(relayed.try_recv().is_err());
        }
    }
}

fn responses_ask(body: &str) -> Vec<u8> {
    format!(
        "POST {RESPONSES_PATH} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {TOKEN}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

const CODEX_ASKED: &str = r#"{"model":"deepseek-flash","stream":true,"input":[{"type":"message","role":"user","content":[{"type":"input_text","text":"say hi"}]}],"tools":[],"tool_choice":"auto","reasoning":{"summary":"auto"},"store":false}"#;

/// Codex's Responses request goes to the relay's chat, with the key, and the
/// chat's stream comes back as Responses events.
#[tokio::test]
async fn a_responses_request_goes_to_the_relays_chat_and_streams_back_as_events() {
    let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n\
               data: {\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":1,\"total_tokens\":6}}\n\n\
               data: [DONE]\n\n";
    let (base, seen) = relay(sse, "text/event-stream").await;
    let address = forwarder(&base).await;
    let (status, head, answer) = ask(address, &responses_ask(CODEX_ASKED)).await;
    assert_eq!(status, 200);
    assert!(head.contains("Content-Type: text/event-stream"));
    let answer = String::from_utf8(answer).unwrap();
    for kind in [
        "response.created",
        "response.output_text.delta",
        "response.output_item.done",
        "response.completed",
    ] {
        assert!(
            answer.contains(&format!("event: {kind}\n")),
            "{kind}: {answer}"
        );
    }
    assert!(answer.contains("\"input_tokens\":5"));
    let upstream = String::from_utf8(seen.await.unwrap()).unwrap();
    assert!(upstream.starts_with("POST /api/v1/ai/v1/deepseek/chat/completions HTTP/1.1\r\n"));
    assert!(
        upstream
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {KEY}"))
    );
    let sent: Value = serde_json::from_str(upstream.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(
        sent["messages"],
        serde_json::json!([{"role":"user","content":"say hi"}])
    );
    assert_eq!(sent["stream"], true);
}

/// The person's own model takes a Responses request as it takes a chat;
/// its refusal (not 401 or 403) passes back as it is, untranslated.
#[tokio::test]
async fn a_responses_request_takes_the_own_route_and_an_upstream_error_passes() {
    let own = tempfile::tempdir().unwrap();
    let refused = r#"{"error":{"message":"rate limited","type":"rate_limit_exceeded"}}"#;
    let (url, mut asked) = endpoint(vec![(429, refused)]).await;
    keep_compatible(own.path(), &url, "their-model-1", "tools");
    let address = own_forwarder("http://127.0.0.1:9/none", own.path(), None).await;
    let (status, head, answer) = ask(address, &responses_ask(CODEX_ASKED)).await;
    assert_eq!((status, answer.as_slice()), (429, refused.as_bytes()));
    assert!(head.contains("Content-Type: application/json"));
    let upstream = asked.recv().await.unwrap();
    assert!(upstream.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    let sent: Value = serde_json::from_str(upstream.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(sent["model"], "their-model-1");
    assert!(sent["messages"].is_array() && sent.get("input").is_none());
}

/// Codex itself (`codex exec`, 0.165, on `PATH`) through the forwarder to a
/// stand-in chat model: a tool call it runs, then its answer. Run by hand
/// (`--ignored`): it needs Codex installed, and no real model is asked.
#[tokio::test]
#[ignore]
async fn codex_exec_runs_a_tool_turn_through_the_forwarder() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let model = listener.local_addr().unwrap();
    let (took, mut taken) = tokio::sync::mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let mut chunk = [0u8; 65536];
            let end = loop {
                if let Some(end) = find_head_end(&bytes) {
                    break end;
                }
                let read = stream.read(&mut chunk).await.unwrap();
                bytes.extend_from_slice(&chunk[..read]);
            };
            let head = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
            let length: usize = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .map_or(0, |value| value.trim().parse().unwrap());
            while bytes.len() < end + 4 + length {
                let read = stream.read(&mut chunk).await.unwrap();
                bytes.extend_from_slice(&chunk[..read]);
            }
            let body = String::from_utf8_lossy(&bytes[end + 4..]).into_owned();
            let sse = if body.contains("tool_call_id") {
                "data: {\"choices\":[{\"delta\":{\"content\":\"done: \"}}]}\n\n\
                 data: {\"choices\":[{\"delta\":{\"content\":\"the command ran\"},\"finish_reason\":\"stop\"}]}\n\n\
                 data: {\"choices\":[],\"usage\":{\"prompt_tokens\":40,\"completion_tokens\":4,\"total_tokens\":44}}\n\n\
                 data: [DONE]\n\n"
            } else {
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"Run it.\"}}]}\n\n\
                 data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_e2e\",\"type\":\"function\",\"function\":{\"name\":\"exec_command\",\"arguments\":\"{\\\"cmd\\\":\"}}]}}]}\n\n\
                 data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"echo lamp-e2e-$((40+2))\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n\
                 data: [DONE]\n\n"
            };
            let _ = took.send(body);
            let head =
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
            stream.write_all(head.as_bytes()).await.unwrap();
            stream.write_all(sse.as_bytes()).await.unwrap();
        }
    });
    let address = forwarder(&format!("http://{model}/v1")).await;
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join("config.toml"),
        format!(
            "model = \"deepseek-flash\"\nmodel_provider = \"lampos\"\n\
             [model_providers.lampos]\nname = \"lampos\"\n\
             base_url = \"http://{address}/v1/deepseek\"\nwire_api = \"responses\"\n\
             env_key = \"PAI_HERMES_TOKEN\"\nrequest_max_retries = 0\nstream_max_retries = 0\n"
        ),
    )
    .unwrap();
    let work = home.path().to_path_buf();
    let ran = tokio::task::spawn_blocking(move || {
        std::process::Command::new("codex")
            .args(["exec", "--skip-git-repo-check", "-C"])
            .arg(&work)
            .arg("Run the command, then say what happened.")
            .env("CODEX_HOME", &work)
            .env("PAI_HERMES_TOKEN", TOKEN)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap()
    });
    let ran = tokio::time::timeout(Duration::from_secs(120), ran)
        .await
        .unwrap()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stdout);
    let logged = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{said}\n{logged}");
    assert!(said.contains("done: the command ran"), "{said}\n{logged}");
    let first = taken.recv().await.unwrap();
    assert!(first.contains("\"exec_command\"") && !first.contains("\"input\""));
    let second = taken.recv().await.unwrap();
    assert!(
        second.contains("lamp-e2e-42"),
        "the command's output: {second}"
    );
    assert!(second.contains("\"reasoning_content\":\"Run it.\""));
}

/// The person's key refused (401) on a Responses request: the relay takes
/// the same chat, and its answer comes back as Responses events.
#[tokio::test]
async fn a_responses_request_refused_by_the_own_key_goes_to_the_relay() {
    let own = tempfile::tempdir().unwrap();
    let (url, mut asked) = endpoint(vec![(401, r#"{"error":"bad key"}"#)]).await;
    let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\ndata: [DONE]\n\n";
    let (relay_base, seen) = relay(sse, "text/event-stream").await;
    keep_compatible(own.path(), &url, "their-model-1", "tools");
    let address = own_forwarder(&relay_base, own.path(), None).await;
    let (status, head, answer) = ask(address, &responses_ask(CODEX_ASKED)).await;
    assert_eq!(status, 200);
    assert!(head.contains("Content-Type: text/event-stream"));
    assert!(
        String::from_utf8(answer)
            .unwrap()
            .contains("event: response.completed\n")
    );
    let first = asked.recv().await.unwrap();
    assert!(
        first.contains("\"their-model-1\""),
        "the person's model first"
    );
    let upstream = String::from_utf8(seen.await.unwrap()).unwrap();
    assert!(upstream.starts_with("POST /api/v1/ai/v1/deepseek/chat/completions HTTP/1.1\r\n"));
    assert!(
        upstream
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {KEY}"))
    );
    let sent: Value = serde_json::from_str(upstream.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(sent["model"], MODEL);
}

#[tokio::test]
async fn claude_codes_messages_go_as_a_chat_and_stream_back_as_anthropics() {
    let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    let (base, seen) = relay(sse, "text/event-stream").await;
    let address = forwarder(&base).await;
    let body = r#"{"model":"claude-sonnet-4-5","max_tokens":32000,"stream":true,"messages":[{"role":"user","content":"say hi"}]}"#;
    // Claude Code's `ANTHROPIC_API_KEY` comes as `x-api-key`.
    let raw = format!(
        "POST {MESSAGES_PATH}?beta=true HTTP/1.1\r\nx-api-key: {TOKEN}\r\n\
         anthropic-version: 2023-06-01\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let (status, head, answer) = ask(address, raw.as_bytes()).await;
    assert_eq!(status, 200);
    assert!(head.contains("Content-Type: text/event-stream"));
    let answer = String::from_utf8(answer).unwrap();
    assert!(answer.starts_with("event: message_start\n"), "{answer}");
    assert!(answer.contains(r#""model":"claude-sonnet-4-5""#));
    assert!(
        answer.contains(r#"{"text":"hi","type":"text_delta"}"#),
        "{answer}"
    );
    assert!(answer.ends_with("event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"));
    let upstream = String::from_utf8(seen.await.unwrap()).unwrap();
    assert!(upstream.starts_with("POST /api/v1/ai/v1/deepseek/chat/completions HTTP/1.1\r\n"));
    assert!(!upstream.contains(TOKEN));
    let sent: Value =
        serde_json::from_str(&upstream[find_head_end(upstream.as_bytes()).unwrap() + 4..]).unwrap();
    assert_eq!(sent["model"], MODEL);
    assert_eq!(
        sent["messages"],
        serde_json::json!([{"role": "user", "content": "say hi"}])
    );
}

#[tokio::test]
async fn count_tokens_is_answered_here_and_a_wrong_x_api_key_is_refused() {
    let address = forwarder("http://127.0.0.1:9/none").await;
    let body = r#"{"model":"claude-sonnet-4-5","messages":[{"role":"user","content":"hi"}]}"#;
    let raw = |key: &str| {
        format!(
            "POST {COUNT_PATH} HTTP/1.1\r\nx-api-key: {key}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
    };
    let (status, _, answer) = ask(address, raw(TOKEN).as_bytes()).await;
    assert_eq!(
        (status, answer.as_slice()),
        (200, &br#"{"input_tokens":8}"#[..])
    );
    assert_eq!(ask(address, raw("wrong").as_bytes()).await.0, 401);
}

/// Claude Code's Messages request, not streamed, on `x-api-key`.
fn messages_asked() -> Vec<u8> {
    let body = r#"{"model":"claude-haiku-4-5","max_tokens":64,"messages":[{"role":"user","content":"hi"}]}"#;
    format!(
        "POST {MESSAGES_PATH} HTTP/1.1\r\nx-api-key: {TOKEN}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// A Messages request takes the chat's own route: the person's model with
/// their key and `model` made theirs, its JSON answer made Anthropic's.
#[tokio::test]
async fn claude_codes_messages_go_to_the_own_model_as_a_chat_does() {
    let own = tempfile::tempdir().unwrap();
    let said = r#"{"choices":[{"message":{"role":"assistant","content":"hello"},"finish_reason":"stop"}]}"#;
    let (url, mut asked) = endpoint(vec![(200, said)]).await;
    keep_compatible(own.path(), &url, "their-model-1", "tools");
    let address = own_forwarder("http://127.0.0.1:9/none", own.path(), None).await;
    let (status, _, answer) = ask(address, &messages_asked()).await;
    assert_eq!(status, 200);
    let answer: Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!(
        (
            &answer["model"],
            &answer["content"][0]["text"],
            &answer["stop_reason"]
        ),
        (
            &Value::from("claude-haiku-4-5"),
            &Value::from("hello"),
            &Value::from("end_turn")
        )
    );
    let upstream = asked.recv().await.unwrap();
    assert!(upstream.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    assert!(
        upstream
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {OWN_KEY}"))
    );
    let sent: Value = serde_json::from_str(upstream.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(sent["model"], "their-model-1");
    assert_eq!(
        sent["messages"],
        serde_json::json!([{"role": "user", "content": "hi"}])
    );
}

/// The person's key refused (403): the Messages request goes to the relay,
/// as the chat would.
#[tokio::test]
async fn claude_codes_messages_fall_back_to_the_relay_on_a_refused_own_key() {
    let own = tempfile::tempdir().unwrap();
    let (url, mut asked) = endpoint(vec![(403, r#"{"error":"bad key"}"#)]).await;
    let finished = r#"{"choices":[{"message":{"content":"hi"},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":5}}"#;
    let (relay_base, mut relayed) = endpoint(vec![(200, finished)]).await;
    keep_compatible(own.path(), &url, "their-model-1", "tools");
    let address = own_forwarder(&relay_base, own.path(), None).await;
    let (status, _, answer) = ask(address, &messages_asked()).await;
    assert_eq!(status, 200);
    let answer: Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!(answer["type"], "message");
    assert_eq!(answer["usage"]["output_tokens"], 5);
    assert!(
        asked.recv().await.is_some(),
        "the person's model was asked first"
    );
    let upstream = relayed.recv().await.unwrap();
    assert!(
        upstream
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {KEY}"))
    );
    let sent: Value = serde_json::from_str(upstream.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(sent["model"], MODEL);
}

/// The token in either header is enough, whichever comes first and
/// whatever the other holds (a stray `ANTHROPIC_API_KEY` beside it).
#[tokio::test]
async fn either_token_header_holding_the_token_is_enough() {
    let address = forwarder("http://127.0.0.1:9/none").await;
    let body = r#"{"messages":[]}"#;
    for headers in [
        format!("x-api-key: sk-ant-stray\r\nAuthorization: Bearer {TOKEN}\r\n"),
        format!("Authorization: Bearer {TOKEN}\r\nx-api-key: sk-ant-stray\r\n"),
        format!("Authorization: Bearer wrong\r\nx-api-key: {TOKEN}\r\n"),
        format!("x-api-key: {TOKEN}\r\nAuthorization: Bearer wrong\r\n"),
    ] {
        let raw = format!(
            "POST {COUNT_PATH} HTTP/1.1\r\n{headers}Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        assert_eq!(ask(address, raw.as_bytes()).await.0, 200, "{headers}");
    }
    let raw = format!(
        "POST {COUNT_PATH} HTTP/1.1\r\nx-api-key: wrong\r\nAuthorization: Bearer wrong\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    assert_eq!(ask(address, raw.as_bytes()).await.0, 401);
}

/// An upstream stream cut on the way reaches Claude Code as an `error`
/// event, never as a finished turn.
#[tokio::test]
async fn a_messages_stream_cut_upstream_is_an_error_event() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let up = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut bytes = vec![0u8; 65536];
        let _ = stream.read(&mut bytes).await.unwrap();
        let piece = "data: {\"choices\":[{\"delta\":{\"content\":\"Hal\"}}]}\n\n";
        let cut = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{piece}\r\n",
            piece.len()
        );
        stream.write_all(cut.as_bytes()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        // Dropped with no closing chunk: cut.
    });
    let address = forwarder(&format!("http://{up}/v1/deepseek")).await;
    let body = r#"{"model":"claude-sonnet-4-5","max_tokens":10,"stream":true,"messages":[{"role":"user","content":"hi"}]}"#;
    let raw = format!(
        "POST {MESSAGES_PATH} HTTP/1.1\r\nx-api-key: {TOKEN}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let (status, _, answer) = ask(address, raw.as_bytes()).await;
    let answer = String::from_utf8(answer).unwrap();
    assert_eq!(status, 200);
    assert!(answer.contains(r#""text":"Hal""#), "{answer}");
    assert!(answer.contains("event: error\n"), "{answer}");
    assert!(!answer.contains("message_stop"), "{answer}");
}

/// Gemini CLI's path for `model` and `method`.
fn gemini_path(model: &str, method: &str) -> String {
    format!("{}{model}:{method}", gemini::PREFIX)
}

/// Gemini CLI's turn, streamed, on `x-goog-api-key`: a chat upstream, its
/// stream sent back as Gemini's chunks.
#[tokio::test]
async fn gemini_clis_stream_goes_as_a_chat_and_comes_back_as_geminis() {
    let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    let (base, seen) = relay(sse, "text/event-stream").await;
    let address = forwarder(&base).await;
    let body = r#"{"contents":[{"role":"user","parts":[{"text":"say hi"}]}],"generationConfig":{"maxOutputTokens":65536}}"#;
    let raw = format!(
        "POST {}?alt=sse HTTP/1.1\r\nx-goog-api-key: {TOKEN}\r\nContent-Length: {}\r\n\r\n{body}",
        gemini_path("gemini-3.1-pro-preview", "streamGenerateContent"),
        body.len()
    );
    let (status, head, answer) = ask(address, raw.as_bytes()).await;
    assert_eq!(status, 200);
    assert!(head.contains("Content-Type: text/event-stream"));
    let answer = String::from_utf8(answer).unwrap();
    let chunks: Vec<Value> = answer
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect();
    assert_eq!(
        chunks[0]["candidates"][0]["content"]["parts"],
        serde_json::json!([{"text": "hi"}]),
        "{answer}"
    );
    assert_eq!(chunks[1]["candidates"][0]["finishReason"], "STOP");
    assert_eq!(chunks[1]["modelVersion"], "gemini-3.1-pro-preview");
    let upstream = String::from_utf8(seen.await.unwrap()).unwrap();
    assert!(upstream.starts_with("POST /api/v1/ai/v1/deepseek/chat/completions HTTP/1.1\r\n"));
    assert!(!upstream.contains(TOKEN));
    let sent: Value =
        serde_json::from_str(&upstream[find_head_end(upstream.as_bytes()).unwrap() + 4..]).unwrap();
    assert_eq!(sent["model"], MODEL);
    assert_eq!(sent["max_tokens"], 8192);
    assert_eq!(
        sent["messages"],
        serde_json::json!([{"role": "user", "content": "say hi"}])
    );
}

/// The model router's classifier: one JSON answer, its text the chat's.
#[tokio::test]
async fn gemini_clis_generate_content_is_one_json_answer() {
    let said = r#"{"choices":[{"message":{"role":"assistant","content":"{\"model_choice\":\"flash\"}"},"finish_reason":"stop"}]}"#;
    let (base, seen) = relay(said, "application/json").await;
    let address = forwarder(&base).await;
    let body = r#"{"contents":[{"role":"user","parts":[{"text":"route me"}]}],"generationConfig":{"responseMimeType":"application/json"}}"#;
    let raw = format!(
        "POST {} HTTP/1.1\r\nx-goog-api-key: {TOKEN}\r\nContent-Length: {}\r\n\r\n{body}",
        gemini_path("gemini-3.5-flash-lite", "generateContent"),
        body.len()
    );
    let (status, head, answer) = ask(address, raw.as_bytes()).await;
    assert_eq!(status, 200);
    assert!(head.contains("Content-Type: application/json"));
    let answer: Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!(
        answer["candidates"][0]["content"]["parts"][0]["text"],
        r#"{"model_choice":"flash"}"#
    );
    let upstream = String::from_utf8(seen.await.unwrap()).unwrap();
    let sent: Value =
        serde_json::from_str(&upstream[find_head_end(upstream.as_bytes()).unwrap() + 4..]).unwrap();
    assert_eq!(sent["response_format"]["type"], "json_object");
}

/// `countTokens` is answered here; a wrong key, a method not served and a
/// path off the prefix are refused, before anything goes upstream.
#[tokio::test]
async fn gemini_count_tokens_is_answered_here_and_wrong_asks_are_refused() {
    let address = forwarder("http://127.0.0.1:9/none").await;
    let body = r#"{"contents":[{"role":"user","parts":[{"text":"hi"}]}]}"#;
    let raw = |method: &str, path: &str, key: &str| {
        format!(
            "{method} {path} HTTP/1.1\r\nx-goog-api-key: {key}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
    };
    let count = gemini_path("gemini-2.5-flash", "countTokens");
    let (status, _, answer) = ask(address, raw("POST", &count, TOKEN).as_bytes()).await;
    assert_eq!(
        (status, answer.as_slice()),
        (200, &br#"{"totalTokens":11}"#[..])
    );
    for (method, path, key, refused) in [
        ("POST", count.as_str(), "wrong", 401),
        ("POST", count.as_str(), "", 401),
        ("GET", count.as_str(), TOKEN, 405),
        (
            "POST",
            &gemini_path("gemini-2.5-flash", "embedContent"),
            TOKEN,
            404,
        ),
        (
            "POST",
            "/v1beta/models/gemini-2.5-flash:generateContent",
            TOKEN,
            404,
        ),
    ] {
        let (status, _, _) = ask(address, raw(method, path, key).as_bytes()).await;
        assert_eq!(status, refused, "{method} {path} {key}");
    }
    assert_eq!(
        asked_name("POST", &gemini_path("secret-words", "generateContent")),
        "POST /v1/deepseek/v1beta/models/…"
    );
}

/// #10724 step 5: each request the forwarder answers is said on
/// `cloud/model_calls` by its route and status, never its token, body or
/// query; a search's path (which holds its token) is named `search` only.
#[tokio::test]
async fn each_answered_request_is_said_on_model_calls_without_its_words() {
    let root = std::env::temp_dir().join(format!("model-calls-{}", std::process::id()));
    let bus = pai_bus::Bus::new(&root).unwrap();
    let mut seen = bus
        .subscribe_typed(
            pai_msgs::ModelCall::TOPIC,
            "check",
            pai_msgs::ModelCall::TYPE,
        )
        .unwrap();
    receipts_on(&bus).unwrap();
    let (base, _) = relay("{\"data\":[]}", "application/json").await;
    let address = forwarder(&base).await;
    let raw = format!("GET {MODELS_PATH} HTTP/1.1\r\nAuthorization: Bearer {TOKEN}\r\n\r\n");
    assert_eq!(ask(address, raw.as_bytes()).await.0, 200);
    let (status, _, _) = ask(address, &chat(Some("short"), "{\"secret\":\"words\"}")).await;
    assert_eq!(status, 401);
    // Answered here, before any request is built: still said, and as
    // Gemini's own route, not `other`.
    let body = r#"{"contents":[{"role":"user","parts":[{"text":"hi"}]}]}"#;
    let count = format!(
        "POST {} HTTP/1.1\r\nx-goog-api-key: {TOKEN}\r\nContent-Length: {}\r\n\r\n{body}",
        gemini_path("gemini-2.5-flash", "countTokens"),
        body.len()
    );
    assert_eq!(ask(address, count.as_bytes()).await.0, 200);
    let mut told = Vec::new();
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until
        && !(told.iter().any(|(r, s)| r == "models" && *s == 200)
            && told.iter().any(|(r, s)| r == "chat" && *s == 401)
            && told.iter().any(|(r, s)| r == "gemini" && *s == 200))
    {
        // The test's one runtime thread is the forwarder's too: never
        // block it, so the refusal's task can end and say its receipt.
        tokio::time::sleep(Duration::from_millis(20)).await;
        if let Some(message) = seen.recv(Duration::ZERO).unwrap() {
            let text = String::from_utf8_lossy(&message.payload).into_owned();
            assert!(!text.contains(TOKEN) && !text.contains("secret"), "{text}");
            let call: pai_msgs::ModelCall = message.parse().unwrap();
            told.push((call.route, call.status));
        }
    }
    assert!(
        told.iter().any(|(r, s)| r == "models" && *s == 200),
        "{told:?}"
    );
    assert!(
        told.iter().any(|(r, s)| r == "chat" && *s == 401),
        "{told:?}"
    );
    assert!(
        told.iter().any(|(r, s)| r == "gemini" && *s == 200),
        "{told:?}"
    );
    assert_eq!(
        route_of(&gemini_path("any", "streamGenerateContent")),
        "gemini"
    );
    assert_eq!(route_of("/v1/search/…"), "search");
    assert_eq!(route_of(RESPONSES_PATH), "responses");
    assert_eq!(route_of(MESSAGES_PATH), "messages");
    drop(seen);
    let _ = std::fs::remove_dir_all(root);
}
