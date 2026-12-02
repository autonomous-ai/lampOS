//! Developer-only, bounded text completion through lamp-cloud's local forwarder.
//! This lane has no task engine, bus messages, provider keys or model selection.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs::OpenOptions,
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    task::JoinSet,
};

pub const SWITCH: &str = "LAMP_TASKS_THINK";
pub const SOCKET: &str = "/run/lampos-tasks/think.sock";
const ENDPOINT: &str = "http://127.0.0.1:7741/v1/deepseek/chat/completions";
pub const MAX_PROMPT_BYTES: usize = 8192;
pub const MAX_SYSTEM_BYTES: usize = 4096;
pub const MAX_LINE_BYTES: usize = 16 * 1024;
pub const MAX_BODY_BYTES: usize = 64 * 1024;
pub const MAX_TEXT_BYTES: usize = 16 * 1024;
pub const MAX_REPLY_BYTES: usize = 100 * 1024;
pub const MAX_IN_FLIGHT: usize = 4;
pub const READ_WAIT: Duration = Duration::from_millis(300);
pub const WRITE_WAIT: Duration = Duration::from_millis(300);
pub const CONNECT_WAIT: Duration = Duration::from_millis(300);
pub const MODEL_WAIT: Duration = Duration::from_secs(8);
pub const CLIENT_WAIT: Duration = Duration::from_secs(9);
const STOP_TICK: Duration = Duration::from_millis(10);

pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

// Private configuration: callers cannot supply another address, model or token.
struct Settings {
    socket: PathBuf,
    token: PathBuf,
    endpoint: String,
    model_wait: Duration,
}

/// Owns the only worker. Dropping it cancels all async I/O and joins the worker,
/// including on a Tasks startup error. No per-client threads or waiting queue.
pub struct Running {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Off means no token read, directory, socket, client, runtime or worker.
pub fn start_lamp(tasks_enabled: bool, stop: Arc<AtomicBool>) -> io::Result<Option<Running>> {
    if !tasks_enabled || !on(std::env::var(SWITCH).ok().as_deref()) {
        return Ok(None);
    }
    start(
        true,
        Settings {
            socket: SOCKET.into(),
            token: crate::hermes_config::TOKEN_PATH.into(),
            endpoint: ENDPOINT.into(),
            model_wait: MODEL_WAIT,
        },
        stop,
    )
}

fn unavailable() -> io::Error {
    io::Error::other("think unavailable")
}

fn read_token(path: &Path) -> io::Result<String> {
    // NONBLOCK prevents a substituted FIFO from blocking startup before fstat.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(|_| unavailable())?;
    if !file.metadata().map_err(|_| unavailable())?.is_file() {
        return Err(unavailable());
    }
    let mut text = String::new();
    file.take(130)
        .read_to_string(&mut text)
        .map_err(|_| unavailable())?;
    let token = text.trim();
    if text.len() >= 130 || !crate::hermes_config::token_is_plain(token) {
        return Err(unavailable());
    }
    Ok(token.to_owned())
}

fn start(
    enabled: bool,
    settings: Settings,
    external_stop: Arc<AtomicBool>,
) -> io::Result<Option<Running>> {
    if !enabled {
        return Ok(None);
    }
    let token = read_token(&settings.token)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| unavailable())?;
    // reqwest's TLS features are unified across the workspace. Supply a
    // private provider so unrelated crates cannot make client construction
    // panic for lack of a global provider. No roots: this HTTP-only lane
    // cannot accidentally become an authenticated HTTPS client.
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| unavailable())?
    .with_root_certificates(rustls::RootCertStore::empty())
    .with_no_client_auth();
    let client = reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(CONNECT_WAIT)
        .timeout(settings.model_wait)
        .build()
        .map_err(|_| unavailable())?;
    let (listener, binding) = crate::runtime::bind(&settings.socket).map_err(|_| unavailable())?;
    let stop = Arc::new(AtomicBool::new(false));
    let local_stop = stop.clone();
    let worker = thread::Builder::new().name("tasks-think".into()).spawn(move || {
        let _binding = binding;
        runtime.block_on(async move {
            let Ok(listener) = UnixListener::from_std(listener) else { return; };
            let mut jobs = JoinSet::new();
            let mut tick = tokio::time::interval(STOP_TICK);
            loop {
                if local_stop.load(Ordering::Acquire) || external_stop.load(Ordering::Acquire) { break; }
                tokio::select! {
                    biased;
                    _ = tick.tick() => {},
                    _ = jobs.join_next(), if !jobs.is_empty() => {},
                    accepted = listener.accept() => {
                        let Ok((mut stream, _)) = accepted else { break; };
                        if jobs.len() >= MAX_IN_FLIGHT {
                            // One nonblocking best-effort reply; overload never queues work.
                            if let Ok(mut stream) = stream.into_std() {
                                let _ = std::io::Write::write(&mut stream, b"{\"error\":\"busy\"}\n");
                            }
                            continue;
                        }
                        let client = client.clone();
                        let token = token.clone();
                        let endpoint = settings.endpoint.clone();
                        jobs.spawn(async move {
                            let _ = tokio::time::timeout(CLIENT_WAIT, async {
                                let result = complete(&mut stream, &client, &endpoint, &token).await;
                                let reply = match result { Ok(text) => json!({"text": text}), Err(error) => json!({"error": error}) };
                                let _ = tokio::time::timeout(WRITE_WAIT, write_reply(&mut stream, reply)).await;
                            }).await;
                        });
                    }
                }
            }
            jobs.abort_all();
            while jobs.join_next().await.is_some() {}
        });
    }).map_err(|_| unavailable())?;
    Ok(Some(Running {
        stop,
        worker: Some(worker),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    prompt: String,
    system: Option<String>,
}

fn parse(line: &[u8]) -> Result<Request, &'static str> {
    let request: Request = serde_json::from_slice(line).map_err(|_| "invalid_request")?;
    if request.prompt.trim().is_empty()
        || request.prompt.len() > MAX_PROMPT_BYTES
        || request
            .system
            .as_ref()
            .is_some_and(|s| s.len() > MAX_SYSTEM_BYTES)
    {
        return Err("invalid_request");
    }
    Ok(request)
}

async fn read_line(stream: &mut UnixStream) -> Result<Vec<u8>, &'static str> {
    let mut line = Vec::new();
    let mut buffer = [0; 1024];
    loop {
        let n = stream
            .read(&mut buffer)
            .await
            .map_err(|_| "invalid_request")?;
        if n == 0 {
            return Err("invalid_request");
        }
        let end = buffer[..n].iter().position(|b| *b == b'\n');
        let taken = end.map_or(n, |i| i + 1);
        if line.len() + taken > MAX_LINE_BYTES {
            return Err("request_too_large");
        }
        line.extend_from_slice(&buffer[..taken]);
        if end.is_some() {
            return Ok(line);
        }
    }
}

async fn complete(
    stream: &mut UnixStream,
    client: &reqwest::Client,
    endpoint: &str,
    token: &str,
) -> Result<String, &'static str> {
    let line = tokio::time::timeout(READ_WAIT, read_line(stream))
        .await
        .map_err(|_| "read_timeout")??;
    let request = parse(&line)?;
    let mut messages = Vec::with_capacity(2);
    if let Some(system) = request.system {
        messages.push(json!({"role":"system", "content":system}));
    }
    messages.push(json!({"role":"user", "content":request.prompt}));
    let body = serde_json::to_vec(
        &json!({"model":crate::hermes_config::MODEL,"stream":false,"messages":messages}),
    )
    .map_err(|_| "invalid_request")?;
    if body.len() > MAX_BODY_BYTES {
        return Err("request_too_large");
    }
    // The credential is added only here, never accepted from the local caller.
    let mut response = client
        .post(endpoint)
        .bearer_auth(token)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .await
        .map_err(backend_error)?;
    if !response.status().is_success() {
        return Err("backend_error");
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_BODY_BYTES as u64)
    {
        return Err("backend_reply_too_large");
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(backend_error)? {
        if body.len() + chunk.len() > MAX_BODY_BYTES {
            return Err("backend_reply_too_large");
        }
        body.extend_from_slice(&chunk);
    }
    extract(&body)
}

fn backend_error(error: reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "backend_timeout"
    } else {
        "backend_unavailable"
    }
}

fn extract(body: &[u8]) -> Result<String, &'static str> {
    let value: Value = serde_json::from_slice(body).map_err(|_| "backend_invalid_reply")?;
    let choice = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|v| v.first())
        .ok_or("backend_invalid_reply")?;
    let message = &choice["message"];
    if choice["finish_reason"] == "content_filter"
        || message.get("refusal").is_some_and(|v| !v.is_null())
    {
        return Err("backend_refused");
    }
    let text = message["content"].as_str().ok_or("backend_invalid_reply")?;
    if text.trim().is_empty() {
        return Err("backend_empty_reply");
    }
    if text.len() > MAX_TEXT_BYTES {
        return Err("backend_reply_too_large");
    }
    Ok(text.to_owned())
}

async fn write_reply(stream: &mut UnixStream, reply: Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(&reply)?;
    if bytes.len() + 1 > MAX_REPLY_BYTES {
        bytes = b"{\"error\":\"backend_reply_too_large\"}".to_vec();
    }
    bytes.push(b'\n');
    stream.write_all(&bytes).await?;
    stream.shutdown().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        os::unix::{
            fs::{PermissionsExt, symlink},
            net::UnixStream as StdStream,
        },
        sync::mpsc,
        time::Instant,
    };
    const TOKEN: &str = "test_local_token_01234567890123456789";
    const GOOD: &str =
        r#"{"choices":[{"message":{"content":"mock answer"},"finish_reason":"stop"}]}"#;

    struct Fixture {
        _dir: tempfile::TempDir,
        socket: PathBuf,
        server: Option<Running>,
        stop: Arc<AtomicBool>,
    }
    impl Fixture {
        fn new(endpoint: String, model_wait: Duration) -> Self {
            let dir = tempfile::Builder::new()
                .prefix("think-")
                .tempdir_in("/tmp")
                .unwrap();
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
            let token = dir.path().join("token");
            std::fs::write(&token, TOKEN).unwrap();
            let socket = dir.path().join("think.sock");
            let stop = Arc::new(AtomicBool::new(false));
            let server = start(
                true,
                Settings {
                    socket: socket.clone(),
                    token,
                    endpoint,
                    model_wait,
                },
                stop.clone(),
            )
            .unwrap();
            Self {
                _dir: dir,
                socket,
                server,
                stop,
            }
        }
        fn connect(&self) -> StdStream {
            let stream = StdStream::connect(&self.socket).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            stream
        }
        fn call(&self, line: &[u8]) -> Value {
            let mut stream = self.connect();
            stream.write_all(line).unwrap();
            answer(stream)
        }
    }
    fn answer(stream: StdStream) -> Value {
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
    fn stub(
        status: &str,
        body: &str,
        count: usize,
        delay: Duration,
    ) -> (String, JoinHandle<Vec<Value>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!(
            "http://{}/v1/deepseek/chat/completions",
            listener.local_addr().unwrap()
        );
        let status = status.to_owned();
        let body = body.to_owned();
        let worker = thread::spawn(move || {
            let mut requests = Vec::new();
            for _ in 0..count {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert_eq!(line, "POST /v1/deepseek/chat/completions HTTP/1.1\r\n");
                let mut length = 0;
                let mut auth = false;
                loop {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    if line.trim() == format!("authorization: Bearer {TOKEN}") {
                        auth = true;
                    }
                }
                assert!(auth);
                let mut sent = vec![0; length];
                reader.read_exact(&mut sent).unwrap();
                requests.push(serde_json::from_slice(&sent).unwrap());
                thread::sleep(delay);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
            requests
        });
        (endpoint, worker)
    }

    #[test]
    fn exact_on_and_off_has_no_effects() {
        for value in [
            None,
            Some(""),
            Some("ON"),
            Some("true"),
            Some("1"),
            Some(" on"),
        ] {
            assert!(!on(value));
        }
        assert!(on(Some("on")));
        assert!(start_lamp(false, Arc::default()).unwrap().is_none());
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("not-created");
        assert!(
            start(
                false,
                Settings {
                    socket: parent.join("think.sock"),
                    token: parent.join("no-token"),
                    endpoint: "invalid".into(),
                    model_wait: MODEL_WAIT
                },
                Arc::default()
            )
            .unwrap()
            .is_none()
        );
        assert!(!parent.exists());
    }

    #[test]
    fn malformed_and_field_bounds() {
        for input in [
            r#"{}"#,
            r#"{"prompt":""}"#,
            r#"{"prompt":"   "}"#,
            r#"{"prompt":4}"#,
            r#"{"prompt":"x","model":"bad"}"#,
            r#"{"prompt":"x","prompt":"y"}"#,
            r#"{"prompt":"x","system":4}"#,
            "{",
        ] {
            assert!(parse(input.as_bytes()).is_err(), "{input}");
        }
        assert!(parse(&serde_json::to_vec(&json!({"prompt":"x".repeat(MAX_PROMPT_BYTES),"system":"y".repeat(MAX_SYSTEM_BYTES)})).unwrap()).is_ok());
        for request in [
            json!({"prompt":"x".repeat(MAX_PROMPT_BYTES+1)}),
            json!({"prompt":"x","system":"y".repeat(MAX_SYSTEM_BYTES+1)}),
        ] {
            assert!(parse(&serde_json::to_vec(&request).unwrap()).is_err());
        }
    }

    #[test]
    fn token_is_bounded_plain_regular_and_not_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token");
        for bad in [
            "".into(),
            "x".repeat(131),
            format!("{TOKEN}\r\nAuthorization: bad"),
        ] {
            std::fs::write(&path, bad).unwrap();
            assert!(read_token(&path).is_err());
        }
        std::fs::write(&path, format!("{TOKEN}\n")).unwrap();
        assert_eq!(read_token(&path).unwrap(), TOKEN);
        let link = dir.path().join("link");
        symlink(&path, &link).unwrap();
        assert!(read_token(&link).is_err());
        assert!(read_token(dir.path()).is_err());
        let fifo = dir.path().join("fifo");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        assert!(read_token(&fifo).is_err());
    }

    #[test]
    fn mock_completion_and_first_repeated_latency() {
        let (endpoint, backend) = stub("200 OK", GOOD, 6, Duration::ZERO);
        let fixture = Fixture::new(endpoint, MODEL_WAIT);
        let mut times = Vec::new();
        for _ in 0..6 {
            let start = Instant::now();
            assert_eq!(
                fixture.call(b"{\"prompt\":\"test question\",\"system\":\"test instruction\"}\n"),
                json!({"text":"mock answer"})
            );
            times.push(start.elapsed().as_micros());
        }
        eprintln!(
            "think stub connect-to-full-reply us: first={}, repeated={:?}",
            times[0],
            &times[1..]
        );
        for request in backend.join().unwrap() {
            assert_eq!(
                request,
                json!({"model":"deepseek-flash","stream":false,"messages":[{"role":"system","content":"test instruction"},{"role":"user","content":"test question"}]})
            );
        }
    }

    #[test]
    fn local_errors_partial_eof_and_oversize() {
        let fixture = Fixture::new("http://127.0.0.1:1".into(), MODEL_WAIT);
        assert_eq!(
            fixture.call(b"not json\n"),
            json!({"error":"invalid_request"})
        );
        assert_eq!(
            fixture.call(&vec![b'x'; MAX_LINE_BYTES + 1]),
            json!({"error":"request_too_large"})
        );
        let mut stream = fixture.connect();
        stream.write_all(b"{\"prompt\":").unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        assert_eq!(answer(stream), json!({"error":"invalid_request"}));
        let start = Instant::now();
        assert_eq!(fixture.call(b"{"), json!({"error":"read_timeout"}));
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(
            fixture.call(b"{\"prompt\":\"x\"}\n"),
            json!({"error":"backend_unavailable"})
        );
    }

    #[test]
    fn provider_failures_are_fixed_errors_and_never_retried() {
        for (status, body, expected) in [
            (
                "503 Unavailable",
                "secret provider failure",
                "backend_error",
            ),
            ("302 Found", "secret redirect", "backend_error"),
            ("200 OK", "not json", "backend_invalid_reply"),
            (
                "200 OK",
                r#"{"choices":[{"message":{"content":" "}}]}"#,
                "backend_empty_reply",
            ),
            (
                "200 OK",
                r#"{"choices":[{"message":{"content":"secret", "refusal":"secret reason"}}]}"#,
                "backend_refused",
            ),
            (
                "200 OK",
                r#"{"choices":[{"finish_reason":"content_filter","message":{"content":"secret"}}]}"#,
                "backend_refused",
            ),
            ("200 OK", r#"{"choices":[]}"#, "backend_invalid_reply"),
        ] {
            let (endpoint, backend) = stub(status, body, 1, Duration::ZERO);
            let fixture = Fixture::new(endpoint, MODEL_WAIT);
            assert_eq!(
                fixture.call(b"{\"prompt\":\"secret prompt\"}\n"),
                json!({"error":expected})
            );
            assert_eq!(backend.join().unwrap().len(), 1);
        }
        let huge = "x".repeat(MAX_BODY_BYTES + 1);
        let (endpoint, backend) = stub("200 OK", &huge, 1, Duration::ZERO);
        let fixture = Fixture::new(endpoint, MODEL_WAIT);
        assert_eq!(
            fixture.call(b"{\"prompt\":\"x\"}\n"),
            json!({"error":"backend_reply_too_large"})
        );
        backend.join().unwrap();
        assert_eq!(
            extract(
                &serde_json::to_vec(
                    &json!({"choices":[{"message":{"content":"x".repeat(MAX_TEXT_BYTES+1)}}]})
                )
                .unwrap()
            ),
            Err("backend_reply_too_large")
        );
    }

    #[test]
    fn slow_backend_timeout_and_other_intake_are_independent() {
        let (endpoint, backend) = stub("200 OK", GOOD, 1, Duration::from_millis(300));
        let fixture = Fixture::new(endpoint, Duration::from_millis(120));
        let mut slow = fixture.connect();
        slow.write_all(b"{\"prompt\":\"x\"}\n").unwrap();
        let start = Instant::now();
        assert_eq!(fixture.call(b"bad\n"), json!({"error":"invalid_request"}));
        let intake = start.elapsed();
        assert!(intake < Duration::from_millis(100));
        assert_eq!(answer(slow), json!({"error":"backend_timeout"}));
        eprintln!(
            "think slow stub: independent intake={} us, timeout full reply={} us (120 ms test budget)",
            intake.as_micros(),
            start.elapsed().as_micros()
        );
        backend.join().unwrap();
    }

    #[test]
    fn overload_is_bounded_and_drop_cancels_inflight() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!(
            "http://{}/v1/deepseek/chat/completions",
            listener.local_addr().unwrap()
        );
        let (tx, rx) = mpsc::channel();
        let backend = thread::spawn(move || {
            let mut held = Vec::new();
            for _ in 0..MAX_IN_FLIGHT {
                held.push(listener.accept().unwrap().0);
            }
            tx.send(()).unwrap();
            for mut stream in held {
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut buf = Vec::new();
                stream.read_to_end(&mut buf).unwrap();
            }
        });
        let mut fixture = Fixture::new(endpoint, MODEL_WAIT);
        let mut held = Vec::new();
        for _ in 0..MAX_IN_FLIGHT {
            let mut stream = fixture.connect();
            stream.write_all(b"{\"prompt\":\"x\"}\n").unwrap();
            held.push(stream);
        }
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(answer(fixture.connect()), json!({"error":"busy"}));
        let start = Instant::now();
        drop(fixture.server.take());
        assert!(start.elapsed() < Duration::from_millis(500));
        assert!(!fixture.socket.exists());
        for mut stream in held {
            let mut buf = Vec::new();
            stream.read_to_end(&mut buf).unwrap();
            assert!(buf.is_empty());
        }
        backend.join().unwrap();
    }

    #[test]
    fn lifecycle_permissions_external_stop_and_replacement_preserved() {
        let mut fixture = Fixture::new("http://127.0.0.1:1".into(), MODEL_WAIT);
        assert_eq!(
            std::fs::metadata(&fixture.socket)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        fixture.stop.store(true, Ordering::Release);
        let mut server = fixture.server.take().unwrap();
        let start = Instant::now();
        // Join without setting the guard's local stop: prove the runtime's
        // shared stop alone cancels this lane.
        server.worker.take().unwrap().join().unwrap();
        assert!(start.elapsed() < Duration::from_millis(500));
        assert!(!fixture.socket.exists());
        let mut fixture = Fixture::new("http://127.0.0.1:1".into(), MODEL_WAIT);
        std::fs::remove_file(&fixture.socket).unwrap();
        std::fs::write(&fixture.socket, "replacement").unwrap();
        drop(fixture.server.take());
        assert_eq!(
            std::fs::read_to_string(&fixture.socket).unwrap(),
            "replacement"
        );
    }
    #[test]
    fn missing_token_and_unsafe_binding_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let token = dir.path().join("token");
        let socket = dir.path().join("think.sock");
        let settings = || Settings {
            token: token.clone(),
            socket: socket.clone(),
            endpoint: ENDPOINT.into(),
            model_wait: MODEL_WAIT,
        };
        assert!(start(true, settings(), Arc::default()).is_err());
        assert!(!socket.exists());
        std::fs::write(&token, TOKEN).unwrap();
        std::fs::write(&socket, "foreign").unwrap();
        assert!(start(true, settings(), Arc::default()).is_err());
        assert_eq!(std::fs::read_to_string(&socket).unwrap(), "foreign");
    }

    #[test]
    fn trickle_read_does_not_extend_whole_line_deadline() {
        let fixture = Fixture::new("http://127.0.0.1:1".into(), MODEL_WAIT);
        let stream = fixture.connect();
        let mut writer = stream.try_clone().unwrap();
        let trickle = thread::spawn(move || {
            for _ in 0..8 {
                if writer.write_all(b" ").is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(60));
            }
        });
        let start = Instant::now();
        assert_eq!(answer(stream), json!({"error":"read_timeout"}));
        assert!(start.elapsed() < Duration::from_millis(600));
        trickle.join().unwrap();
    }

    #[test]
    fn response_body_progress_does_not_extend_total_http_deadline() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!(
            "http://{}/v1/deepseek/chat/completions",
            listener.local_addr().unwrap()
        );
        let backend = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"
            )
            .unwrap();
            for _ in 0..6 {
                if write!(stream, "1\r\nx\r\n").is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
        let fixture = Fixture::new(endpoint, Duration::from_millis(120));
        let start = Instant::now();
        assert_eq!(
            fixture.call(b"{\"prompt\":\"x\"}\n"),
            json!({"error":"backend_timeout"})
        );
        assert!(start.elapsed() < Duration::from_millis(600));
        backend.join().unwrap();
    }

    #[test]
    fn unread_reply_has_a_whole_write_deadline() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let (mut writer, _unread) = UnixStream::pair().unwrap();
            rustix::net::sockopt::set_socket_send_buffer_size(&writer, 1024).unwrap();
            // JSON escapes expand this allowed text to nearly the reply bound.
            let reply = json!({"text":"\u{0001}".repeat(MAX_TEXT_BYTES)});
            assert!(
                tokio::time::timeout(WRITE_WAIT, write_reply(&mut writer, reply))
                    .await
                    .is_err()
            );
        });
    }
}
